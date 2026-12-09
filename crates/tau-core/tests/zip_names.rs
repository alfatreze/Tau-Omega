//! The engine's small ZIP table reader agrees with the real ZIP library on archives it wrote.

use std::io::{Cursor, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

#[test]
fn reads_names_the_zip_library_wrote() {
    for method in [CompressionMethod::Stored, CompressionMethod::Deflated] {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(method);
        writer.add_directory("Roms/", options).unwrap();
        for name in ["Roms/Jet Pac.tap", "Roms/Atic Atac.tzx", "notes.txt"] {
            writer.start_file(name, options).unwrap();
            writer.write_all(&[7u8; 5000]).unwrap();
        }
        let bytes = writer.finish().unwrap().into_inner();
        assert_eq!(
            tau_engine::archive::zip_names(Cursor::new(bytes)).unwrap(),
            ["Roms/Jet Pac.tap", "Roms/Atic Atac.tzx", "notes.txt"]
        );
    }
}
