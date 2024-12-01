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
        .write_all("use embedded_graphics::{image::ImageRaw, pixelcolor::Rgb888};\n".as_bytes())
        .unwrap();
    for file in std::fs::read_dir("images").unwrap() {
        let file = file.unwrap();
        println!("cargo::rerun-if-changed={}", file.path().to_str().unwrap());

        let name = file.file_name().to_str().unwrap().to_ascii_uppercase();

        out_file
            .write_all(
                format!(
                    "\npub const {}: ImageRaw<'_, Rgb888> = ImageRaw::new(&[\n",
                    name
                )
                .as_bytes(),
            )
            .unwrap();

        let file = std::fs::read_to_string(file.path()).unwrap();
        let width = file.find('\n').unwrap();
        for line in file.lines() {
            let mut out_line = String::with_capacity(6 * width + 6);
            out_line.push_str("    ");
            for char in line.bytes() {
                match char {
                    b'_' => {
                        out_line.push_str("0x00, 0x00, 0x00, ");
                    }
                    b'#' => {
                        out_line.push_str("0x04, 0x42, 0x03, ");
                    }
                    _ => panic!("invalid char '{}'", char),
                }
            }
            for _ in line.len()..width {
                out_line.push_str("0x00, 0x00, 0x00, ");
            }
            out_line.push_str("//\n");
            out_file.write_all(out_line.as_bytes()).unwrap();
        }
        out_file
            .write_all(format!("], {});\n", width).as_bytes())
            .unwrap();
    }
}
