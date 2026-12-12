//! Checks that disk-backed media (parsed through a FileSource) holds the
//! same bytes as an in-memory parse, for every BITD and sndS child.
use vm_rust::director::chunks::Chunk;
fn main() {
    // Score parsing evaluates behavior parameters through the global player.
    let _player = vm_rust::player::testing::TestPlayer::new();
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).unwrap();
        let mem = vm_rust::director::file::read_director_file_bytes(&bytes, "x", "file:///").unwrap();
        let disk = vm_rust::director::file::read_director_file_at_path(std::path::Path::new(&path), "x", "file:///").unwrap();
        let (mut same, mut diff, mut missing) = (0, 0, 0);
        for (c0, c1) in mem.casts.iter().zip(disk.casts.iter()) {
            for (id, m0) in &c0.members {
                let Some(m1) = c1.members.get(id) else { missing += 1; continue };
                for (a, b) in m0.children.iter().zip(m1.children.iter()) {
                    let (x, y) = match (a, b) {
                        (Some(Chunk::Bitmap(x)), Some(Chunk::Bitmap(y))) => (x.data.load(), y.data.load()),
                        (Some(Chunk::SndSamples(x)), Some(Chunk::SndSamples(y))) => (x.load(), y.load()),
                        (Some(Chunk::Bitmap(_)), _) | (Some(Chunk::SndSamples(_)), _) => { missing += 1; continue }
                        _ => continue,
                    };
                    if x == y { same += 1 } else { diff += 1; if diff < 3 { eprintln!("member {id}: {} vs {} bytes", x.len(), y.len()); } }
                }
            }
        }
        println!("{path}: {same} identical, {diff} differ, {missing} missing");
    }
}
