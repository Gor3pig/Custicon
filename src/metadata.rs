use std::path::Path;

use gio::glib::{self, translate::*};
use gio::prelude::*;
use gio::{Cancellable, File, FileQueryInfoFlags, ffi};

use crate::environment;
use crate::error::{CusticonError, Result};

const CUSTOM_ICON_KEY: &str = "metadata::custom-icon";

pub fn read_custom_icon(folder: &Path) -> Result<Option<String>> {
    let info = File::for_path(folder)
        .query_info(CUSTOM_ICON_KEY, FileQueryInfoFlags::NONE, Cancellable::NONE)
        .map_err(|error| CusticonError::metadata(error.message()))?;
    Ok(info.attribute_string(CUSTOM_ICON_KEY).map(String::from))
}

pub fn write_custom_icon(folder: &Path, uri: Option<&str>) -> Result<()> {
    if environment::in_sandbox() && glib::user_data_dir() != environment::host_data_home() {
        return Err(CusticonError::metadata(
            "gvfs would store the icon in the private folder of the application, where Nautilus cannot see it",
        ));
    }
    let target = File::for_path(folder);
    match uri {
        Some(uri) => target.set_attribute_string(
            CUSTOM_ICON_KEY,
            uri,
            FileQueryInfoFlags::NONE,
            Cancellable::NONE,
        ),
        None => unset_attribute(&target, CUSTOM_ICON_KEY),
    }
    .map_err(|error| CusticonError::metadata(error.message()))?;
    if read_custom_icon(folder)?.as_deref() != uri {
        return Err(not_stored(folder));
    }
    Ok(())
}

pub(crate) fn not_stored(folder: &Path) -> CusticonError {
    CusticonError::metadata(format!("the value was not stored for {}", folder.display()))
}

#[expect(
    unsafe_code,
    reason = "the bindings cannot pass the INVALID type that removes an attribute; both pointers come from live owned values, the value is NULL as documented for this type, and the error is taken over once"
)]
fn unset_attribute(target: &File, name: &str) -> std::result::Result<(), glib::Error> {
    let mut error = std::ptr::null_mut();
    let done = unsafe {
        ffi::g_file_set_attribute(
            target.to_glib_none().0,
            name.to_glib_none().0,
            ffi::G_FILE_ATTRIBUTE_TYPE_INVALID,
            std::ptr::null_mut(),
            ffi::G_FILE_QUERY_INFO_NONE,
            std::ptr::null_mut(),
            &mut error,
        )
    };
    if done != glib::ffi::GFALSE {
        return Ok(());
    }
    if error.is_null() {
        return Err(glib::Error::new(gio::IOErrorEnum::Failed, "unknown error"));
    }
    Err(unsafe { from_glib_full(error) })
}
