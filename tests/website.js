import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import System from 'system';

const SCREENS = 7;
const PATIENCE = 8;
const ROOT = Gio.File.new_for_uri(import.meta.url).get_parent().get_parent();
const ENGLISH = ROOT.resolve_relative_path('data/website/index.html').get_uri();
const FRENCH = ROOT.resolve_relative_path('data/website/fr/index.html').get_uri();
const CURRENT = "[...document.querySelectorAll('.slide')].findIndex(slide => slide.classList.contains('on'))";

let Gtk, WebKit;
try {
    Gtk = (await import('gi://Gtk?version=4.0')).default;
    WebKit = (await import('gi://WebKit?version=6.0')).default;
} catch {
    print('skipped: WebKit is not installed');
    System.exit(0);
}
if (!Gtk.init_check()) {
    print('no display');
    System.exit(1);
}

function until(condition) {
    const end = GLib.get_monotonic_time() + PATIENCE * 1000000;
    const wake = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 20, () => GLib.SOURCE_CONTINUE);
    while (!condition() && GLib.get_monotonic_time() < end)
        GLib.MainContext.default().iteration(true);
    GLib.source_remove(wake);
    return condition();
}

function check(actual, expected, label) {
    if (actual !== expected)
        throw new Error(`${label}: ${actual} instead of ${expected}`);
}

class Browser {
    constructor(address, languages, stored = null) {
        const manager = new WebKit.UserContentManager();
        let source = `Object.defineProperty(navigator, 'languages', {get: () => ${JSON.stringify(languages)}});`;
        if (stored !== null)
            source += `try { localStorage.setItem('custicon-language', '${stored}'); } catch (error) {}`;
        manager.add_script(WebKit.UserScript.new(source, WebKit.UserContentInjectedFrames.ALL_FRAMES, WebKit.UserScriptInjectionTime.START, null, null));
        this.view = new WebKit.WebView({network_session: WebKit.NetworkSession.new_ephemeral(), user_content_manager: manager});
        this.view.set_size_request(1000, 800);
        let is_loaded = false;
        this.view.connect('load-changed', (_view, event) => {
            is_loaded ||= event === WebKit.LoadEvent.FINISHED;
        });
        this.view.load_uri(address);
        check(until(() => is_loaded), true, 'the page is loaded');
    }

    lands(end) {
        const place = () => (this.view.get_uri() ?? '').replace(/index\.html(?=#|$)/, '');
        until(() => place().endsWith(end));
        check(place().endsWith(end), true, `${place()} ends with ${end}`);
    }

    run(script) {
        let result;
        this.view.evaluate_javascript(`JSON.stringify([${script}])`, -1, null, null, null, (view, task) => {
            result = view.evaluate_javascript_finish(task);
        });
        check(until(() => result !== undefined), true, 'the script answers');
        return JSON.parse(result.to_string())[0];
    }

    click(selector) {
        this.run(`document.querySelector('${selector}').click()`);
    }
}

const TESTS = {
    'the language of the browser is followed'() {
        new Browser(ENGLISH, ['fr-FR', 'en']).lands('/website/fr/');
        new Browser(ENGLISH, ['en-US']).lands('/website/');
        new Browser(ENGLISH, ['de-DE']).lands('/website/');
        new Browser(ENGLISH, ['de', 'fr', 'en']).lands('/website/fr/');
    },
    'a remembered choice wins'() {
        new Browser(ENGLISH, ['fr-FR'], 'en').lands('/website/');
        new Browser(ENGLISH, ['en-US'], 'fr').lands('/website/fr/');
        const browser = new Browser(FRENCH, ['fr-FR']);
        browser.run("document.querySelector('[data-language=en]').addEventListener('click', event => event.preventDefault())");
        browser.click('[data-language=en]');
        check(browser.run("localStorage.getItem('custicon-language')"), 'en', 'the stored language');
    },
    'the install section follows the redirection'() {
        new Browser(`${ENGLISH}#install`, ['fr']).lands('/website/fr/#installer');
    },
    'the screens are browsed one at a time'() {
        const browser = new Browser(FRENCH, ['fr']);
        check(browser.run("document.querySelector('.carousel').classList.contains('enhanced')"), true, 'enhanced');
        for (const [selector, count] of [['.slide', SCREENS], ['.slide.on', 1], ['.thumb', SCREENS]])
            check(browser.run(`document.querySelectorAll('${selector}').length`), count, selector);
        check(browser.run(CURRENT), 0, 'the first slide');
        browser.click('.arrow.next');
        check(browser.run(CURRENT), 1, 'the next slide');
        browser.click('.arrow.prev');
        browser.click('.arrow.prev');
        check(browser.run(CURRENT), SCREENS - 1, 'the last slide');
        browser.run("document.querySelectorAll('.thumb')[2].click()");
        check(browser.run(CURRENT), 2, 'the chosen slide');
        for (const state of ['false', 'true']) {
            browser.click('.toggle');
            check(browser.run("document.querySelector('.carousel').dataset.playing"), state, 'playing');
        }
    },
    'a screenshot opens in large'() {
        const browser = new Browser(FRENCH, ['fr']);
        const is_open = "document.querySelector('dialog.lightbox').open";
        browser.click('.showcase a.zoom');
        check(browser.run(is_open), true, 'open');
        browser.click('dialog.lightbox');
        check(browser.run(is_open), false, 'closed');
    },
};

let failed = 0;
for (const [name, test] of Object.entries(TESTS)) {
    try {
        test();
        print(`ok: ${name}`);
    } catch (error) {
        failed += 1;
        print(`FAILED: ${name}: ${error.message}`);
    }
}
System.exit(failed === 0 ? 0 : 1);
