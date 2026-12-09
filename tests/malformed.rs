//! Acceptance: 1,000 malformed fonts fail cleanly and never panic.

mod support;

use std::panic::{catch_unwind, AssertUnwindSafe};

use glyph_font::{tag, Font, SfntFile};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, limit: usize) -> usize {
        if limit == 0 {
            0
        } else {
            (self.next() % limit as u64) as usize
        }
    }
}

fn base_font() -> (Vec<u8>, SfntFile) {
    let bytes = support::fixture_font().to_bytes().expect("fixture write");
    let sfnt = SfntFile::parse(&bytes).expect("fixture sfnt");
    (bytes, sfnt)
}

fn mutate_deep(sfnt: &SfntFile, case: usize, rng: &mut Rng) -> Option<Vec<u8>> {
    let mut copy = sfnt.clone();
    match case % 6 {
        0 => {
            let bytes = copy.tables.get_mut(&tag(b"maxp"))?;
            if bytes.len() >= 6 {
                let value = if rng.below(2) == 0 { 0u16 } else { 0xffffu16 };
                bytes[4..6].copy_from_slice(&value.to_be_bytes());
            }
        }
        1 => {
            let bytes = copy.tables.get_mut(&tag(b"loca"))?;
            bytes.fill(0xff);
        }
        2 => {
            let bytes = copy.tables.get_mut(&tag(b"glyf"))?;
            if bytes.len() >= 2 {
                bytes[0] = 0xff;
                bytes[1] = 0xff;
            }
        }
        3 => {
            let bytes = copy.tables.get_mut(&tag(b"gvar"))?;
            if bytes.len() >= 14 {
                bytes[12] = 0xff;
                bytes[13] = 0xff;
            }
        }
        4 => {
            let tag = if rng.below(2) == 0 {
                *b"GSUB"
            } else {
                *b"GPOS"
            };
            let bytes = copy.tables.get_mut(&tag)?;
            if bytes.len() >= 10 {
                bytes[8] = 0xff;
                bytes[9] = 0xff;
            }
        }
        _ => {
            let bytes = copy.tables.get_mut(&tag(b"cmap"))?;
            if bytes.len() >= 12 {
                bytes[8] = 0xff;
                bytes[9] = 0xff;
            }
        }
    }
    copy.to_bytes().ok()
}

#[test]
fn one_thousand_malformed_fonts_fail_cleanly() {
    let (base, sfnt) = base_font();
    let mut rng = Rng(0x51ce_9135_9e37_79b9);
    let first_table_offset = sfnt
        .records
        .iter()
        .map(|record| record.offset as usize)
        .min()
        .unwrap_or(base.len());
    let mut rejected = 0usize;

    for case in 0..1_000usize {
        let data = match case % 10 {
            0 => {
                // Truncate inside the header/directory, before any table.
                let cut = 1 + rng.below(first_table_offset.saturating_sub(1));
                base[..cut].to_vec()
            }
            1 => {
                // Flip a payload byte in a non-head table: checksum mismatch.
                let candidates: Vec<_> = sfnt
                    .records
                    .iter()
                    .filter(|record| record.tag != tag(b"head") && record.length > 8)
                    .collect();
                let record = candidates[rng.below(candidates.len())];
                let mut bytes = base.clone();
                let index =
                    record.offset as usize + 4 + rng.below(record.length as usize - 8);
                bytes[index] ^= 0xff;
                bytes
            }
            2 => {
                // Point a table record far outside the file.
                let mut bytes = base.clone();
                let record = rng.below(sfnt.records.len());
                let position = 12 + record * 16 + 8;
                bytes[position..position + 4]
                    .copy_from_slice(&0xffff_fff0u32.to_be_bytes());
                bytes
            }
            3 => {
                // Make a table length absurdly large.
                let mut bytes = base.clone();
                let record = rng.below(sfnt.records.len());
                let position = 12 + record * 16 + 12;
                bytes[position..position + 4]
                    .copy_from_slice(&0xffff_fff0u32.to_be_bytes());
                bytes
            }
            4 => {
                // Duplicate a table tag.
                let mut bytes = base.clone();
                let source = rng.below(sfnt.records.len());
                let target = rng.below(sfnt.records.len());
                let source_tag = 12 + source * 16;
                let target_tag = 12 + target * 16;
                let tag = bytes[source_tag..source_tag + 4].to_vec();
                bytes[target_tag..target_tag + 4].copy_from_slice(&tag);
                bytes
            }
            5 => {
                // Corrupt the table count in the header.
                let mut bytes = base.clone();
                let value = if rng.below(2) == 0 { 0u16 } else { 0xffffu16 };
                bytes[4..6].copy_from_slice(&value.to_be_bytes());
                bytes
            }
            6 => {
                // Corrupt the sfnt flavor/version.
                let mut bytes = base.clone();
                bytes[0] = 0xff;
                bytes[1] = 0xff;
                bytes
            }
            7 => {
                // Corrupt hhea numberOfHMetrics while keeping checksums valid.
                let mut copy = sfnt.clone();
                if let Some(bytes) = copy.tables.get_mut(&tag(b"hhea")) {
                    if bytes.len() >= 36 {
                        bytes[34] = 0;
                        bytes[35] = 0;
                    }
                }
                copy.to_bytes().unwrap_or_else(|_| base.clone())
            }
            8 => {
                // Deep table corruption with recomputed checksums.
                mutate_deep(&sfnt, case, &mut rng).unwrap_or_else(|| base.clone())
            }
            _ => {
                // Random byte flips near the beginning of the file.
                let mut bytes = base.clone();
                let flips = 1 + rng.below(8);
                for _ in 0..flips {
                    let index = rng.below(bytes.len());
                    bytes[index] ^= 1 << rng.below(8);
                }
                bytes
            }
        };
        let outcome = catch_unwind(AssertUnwindSafe(|| Font::parse(&data)));
        let parsed = match outcome {
            Ok(parsed) => parsed,
            Err(_) => panic!("parser panicked on malformed case {case}"),
        };
        match parsed {
            Err(_) => rejected += 1,
            Ok(font) => {
                // A mutation that happens to preserve a valid font is allowed
                // only if the sanitized result is itself consistent.
                font.validate()
                    .expect("accepted malformed font must still validate");
            }
        }
    }
    assert!(
        rejected >= 950,
        "expected nearly all malformed inputs to be rejected, got {rejected}"
    );
}

#[test]
fn explicit_structural_corruption_never_panics() {
    let (base, sfnt) = base_font();
    let mut cases: Vec<Vec<u8>> = vec![
        Vec::new(),
        vec![0; 11],
        vec![0; 12],
        b"ttcf00000000".to_vec(),
        base[..12].to_vec(),
        base[..base.len() / 2].to_vec(),
        [0xff; 100].to_vec(),
    ];
    for tag in [
        *b"head", *b"maxp", *b"cmap", *b"loca", *b"glyf", *b"fvar", *b"gvar",
    ] {
        let mut copy = sfnt.clone();
        if let Some(bytes) = copy.tables.get_mut(&tag) {
            bytes.truncate(bytes.len().min(4));
        }
        if let Ok(bytes) = copy.to_bytes() {
            cases.push(bytes);
        }
    }
    for (index, data) in cases.iter().enumerate() {
        let outcome = catch_unwind(AssertUnwindSafe(|| Font::parse(data)));
        assert!(outcome.is_ok(), "panic in structural case {index}");
        assert!(
            outcome.expect("checked").is_err(),
            "structural case {index} unexpectedly parsed"
        );
    }
}
