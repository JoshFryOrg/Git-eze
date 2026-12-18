use super::{archive_rows, duration, needs_whole, side_line, wants_preview};
use crate::app::file_preview::archive::fixtures::zip;
use crate::app::file_preview::load::{Loaded, Pair};
use crate::git::blob::Blob;

#[test]
fn summary_lines_and_the_cap() {
    let side = crate::app::file_preview::summarize(
        "a.bin",
        &Blob {
            size: 2048,
            bytes: vec![0; 16],
            complete: false,
        },
    );
    assert_eq!(side_line(&side), "Binary file, 2.0 KB");
    assert!(!needs_whole(&side), "a summary never needs the whole file");
    let png = crate::app::file_preview::summarize(
        "a.png",
        &Blob {
            size: 20_000_000,
            bytes: b"\x89PNG\r\n\x1a\n".to_vec(),
            complete: false,
        },
    );
    assert!(needs_whole(&png));
    assert!(wants_preview("a.png", false));
    assert!(wants_preview("a.dat", true));
    assert!(!wants_preview("a.rs", false));
}

fn loaded(path: &str, bytes: Vec<u8>) -> Loaded {
    let blob = Blob {
        size: bytes.len() as u64,
        bytes,
        complete: true,
    };
    Loaded {
        side: crate::app::file_preview::summarize(path, &blob),
        blob,
    }
}

#[test]
fn video_lines_and_lengths() {
    assert_eq!(duration(42_500), "0:42");
    assert_eq!(duration(3_725_000), "1:02:05");
    let mut mvhd = vec![0u8; 100];
    mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mvhd[16..20].copy_from_slice(&65_000u32.to_be_bytes());
    let b = |kind: &[u8], body: &[u8]| {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(body);
        v
    };
    let file = [b(b"ftyp", b"isom"), b(b"moov", &b(b"mvhd", &mvhd))].concat();
    let side = loaded("clip.mp4", file).side;
    assert_eq!(side_line(&side), "MP4 video, 128 B, 1:05");
    let pdf = loaded(
        "r.pdf",
        crate::app::file_preview::pdf::fixtures::pdf(3, "Plan"),
    );
    assert!(
        side_line(&pdf.side).ends_with(", 3 pages, “Plan”"),
        "{}",
        side_line(&pdf.side)
    );
}

#[test]
fn archive_rows_show_changes_or_every_entry() {
    let old = loaded(
        "r.docx",
        zip(&[("word/document.xml", b"hello"), ("a", b"1")]),
    );
    let new = loaded(
        "r.docx",
        zip(&[
            ("word/document.xml", b"hello world"),
            ("a", b"1"),
            ("img.png", b"x"),
        ]),
    );
    assert_eq!(side_line(&new.side), "ZIP archive, 313 B, 3 files");
    let pair = Pair {
        old: Some(Ok(old.clone())),
        new: Some(Ok(new)),
    };
    let (rows, cut) = archive_rows(&pair).unwrap();
    assert!(!cut);
    assert_eq!(
        rows.iter()
            .map(|r| (r.letter, r.path.as_str()))
            .collect::<Vec<_>>(),
        [("A", "img.png"), ("M", "word/document.xml")]
    );
    assert_eq!(rows[1].size, "5 B → 11 B");
    let one = Pair {
        old: None,
        new: Some(Ok(old)),
    };
    assert_eq!(archive_rows(&one).unwrap().0.len(), 2);
    assert!(archive_rows(&Pair::default()).is_none());
}
