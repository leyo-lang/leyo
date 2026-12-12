use crate::{fatal, warn};

pub fn init() {
    if std::path::Path::new("leyo_debug").exists() {
        let e = std::fs::remove_dir_all("leyo_debug");
        if let Err(e) = e {
            fatal!(&format!("Could Not Clean Debug Folder: {e}"))
        }
    }

    let e = std::fs::create_dir("leyo_debug");
    if let Err(e) = e {
        fatal!(&format!("Could Not Create Debug Folder: {e}"))
    }
}

pub fn write_to(section: &str, message: &str) {
    use std::io::Write;

    let file = std::fs::File::create(format!("leyo_debug/{section}.log"));

    match file {
        Err(e) => {
            warn!(&format!(
                "Could not create the debug log directory or file: {e}. Check write permissions and whether leyo_debug is a directory."
            ));
        }

        Ok(mut f) => {
            let e = writeln!(f, "{message}");

            if let Err(err) = e {
                warn!(&format!(
                    "Could not write the debug log contents: {err}. Check available disk space and write permissions."
                ));
            }
        }
    };
}
