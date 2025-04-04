use std::{io::Write, path::Path};

use image::ImageReader;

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
        if !file.file_type().unwrap().is_file() {
            continue;
        }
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

    for file in std::fs::read_dir("images/raw").unwrap() {
        let file = file.unwrap();
        if !file.file_type().unwrap().is_file() {
            continue;
        }
        println!("cargo::rerun-if-changed={}", file.path().to_str().unwrap());

        let name = file.file_name().to_str().unwrap().strip_suffix(".png").unwrap().to_ascii_uppercase();
        convert_image_to_binary_raw(file.path(), & name, &mut out_file);
    }


    out_file
        .write_all(
            "pub mod apple {\nuse embedded_graphics::{image::ImageRaw, pixelcolor::BinaryColor};\npub const FRAMES: &[&ImageRaw<'_, BinaryColor>] = &["
                .as_bytes(),
        )
        .unwrap();
    for i in 1..=6572 {
        out_file
            .write_all(format!("&APPLE_{:04},", i).as_bytes())
            .unwrap();
    }
    out_file.write_all("];\n".as_bytes()).unwrap();
    for i in 1..=6572 {
        apple(
            format!("images/badapple/output_{:04}.png", i),
            i,
            &mut out_file,
        );
    }
    out_file.write_all("}\n".as_bytes()).unwrap();
}

fn apple<P: AsRef<Path>, W: Write>(file: P, i: usize, out: &mut W) {
    let file = file.as_ref();
    let image = ImageReader::open(file).unwrap().decode().unwrap();
    assert_eq!(image.width(), 21);
    assert_eq!(image.height(), 16);
    drop(image);
    convert_image_to_binary_raw(file, &format!("APPLE_{:04}", i), out);
}

fn convert_image_to_binary_raw<P: AsRef<Path>, W: Write>(file: P, name: &str, out: &mut W) {
    let image = ImageReader::open(file).unwrap().decode().unwrap();
    let image = image.into_luma8();
    let width = image.width();
    out.write_all(
        format!(
            "pub const {}: ImageRaw<'_, BinaryColor> = ImageRaw::new(&[",
            name
        )
        .as_bytes(),
    )
    .unwrap();
    for y in 0..image.height() {
        let mut byte = 0_u8;
        let mut pos = 0;
        for x in 0..image.width() {
            let pixel = image.get_pixel(x, y).0[0];
            if pixel > 159 {
                byte = byte | (1 << (7 - pos));
            }
            pos += 1;
            if pos == 8 {
                out.write_all(format!("0x{byte:x},").as_bytes()).unwrap();
                pos = 0;
                byte = 0;
            }
        }
        if pos > 0 {
            out.write_all(format!("0x{byte:x},").as_bytes()).unwrap();
        }
    }
    out.write_all(format!("], {});\n", width).as_bytes())
        .unwrap();
}
