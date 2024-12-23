use std::io::Write;

fn main() {
    embuild::espidf::sysenv::output();

    let out_dir = std::env::var("OUT_DIR").unwrap();
    let out_dir = std::path::PathBuf::from(out_dir);

    // lmao all of the code below this is extremely terrible and should be written properly
    let mut out_file = std::fs::File::options()
        .create(true)
        .truncate(true)
        .write(true)
        .open(out_dir.join("images.rs"))
        .unwrap();
    out_file
        .write_all("use embedded_graphics::{image::ImageRaw, pixelcolor::BinaryColor};\n".as_bytes())
        .unwrap();
    for file in std::fs::read_dir("images").unwrap() {
        let file = file.unwrap();
        println!("cargo::rerun-if-changed={}", file.path().to_str().unwrap());

        let name = file.file_name().to_str().unwrap().to_ascii_uppercase();

        out_file
            .write_all(
                format!(
                    "\npub const {}: ImageRaw<'_, BinaryColor> = ImageRaw::new(&[\n",
                    name
                )
                .as_bytes(),
            )
            .unwrap();

        let file = std::fs::read_to_string(file.path()).unwrap();
        let width = file.find('\n').unwrap();
        for line in file.lines() {
            let mut out_line = String::with_capacity(((width / 8) + 1) * 12 + 2);
            out_line.push_str("    ");
            let mut index = 0;
            for char in line.bytes() {
                if index % 8 == 0 {
                    out_line.push_str("0b")
                }
                match char {
                    b'_' => {
                        out_line.push_str("0");
                    }
                    b'#' => {
                        out_line.push_str("1");
                    }
                    _ => panic!("invalid char '{}'", char),
                }
                index += 1;
                if index % 8 == 0 {
                    out_line.push_str(", ")
                }
            }
            // Pad line with empty pixels
            for _ in line.len()..width {
                if index % 8 == 0 {
                    out_line.push_str("0b")
                }
                out_line.push_str("0");
                index += 1;
                if index % 8 == 0 {
                    out_line.push_str(", ")
                }
            }
            // Pad byte with zeros
            if index % 8 != 0 {
                out_line.push_str("_");
                for _ in (index % 8)..8 {
                    out_line.push_str("0");
                }
                out_line.push_str(",");
            }
            out_line.push_str("\n");
            out_file.write_all(out_line.as_bytes()).unwrap();
        }
        out_file
            .write_all(format!("], {});\n", width).as_bytes())
            .unwrap();
    }
}
