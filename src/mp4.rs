// Joins a picture track and a sound track into one ordinary MP4 file. YouTube sends them apart, and cut into
// fragments that many players and phones do not open. Nothing is decoded, so no quality is lost.
use std::{
    fs::File,
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::Path,
};
const MOVIE_SCALE: u64 = 1000;
// No description of a file is larger than this.
const LARGEST: u64 = 64 << 20;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Sample {
    at: u64,
    size: u32,
    length: u32,
    // How much later than it is decoded the picture is shown.
    shift: i32,
    key: bool,
}
struct Track {
    file: BufReader<File>,
    trak: Vec<u8>,
    scale: u64,
    samples: Vec<Sample>,
}
fn n32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
fn n64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().ok()?))
}
// The boxes inside a box: name and content.
fn boxes(mut b: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = vec![];
    while let (Some(size), Some(name)) = (n32(b, 0), b.get(4..8)) {
        let size = if size == 0 { b.len() } else { size as usize };
        let Some(body) = b.get(8..size) else { break };
        out.push((name.try_into().unwrap(), body));
        b = &b[size..];
    }
    out
}
fn find<'a>(b: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(b, |b, name| boxes(b).into_iter().find(|x| x.0 == **name).map(|x| x.1))
}
fn boxed(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend(name);
    out.extend(body);
    out
}
fn numbers(list: impl IntoIterator<Item = u32>) -> Vec<u8> {
    list.into_iter().flat_map(u32::to_be_bytes).collect()
}
fn open(path: &Path) -> Option<Track> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let end = file.get_ref().metadata().ok()?.len();
    let (mut at, mut trak, mut scale) = (0, vec![], 0);
    let (mut usual, mut samples, mut time) = ([0u32; 3], vec![], 0);
    while at + 8 <= end {
        file.seek(SeekFrom::Start(at)).ok()?;
        let mut head = [0; 16];
        file.read_exact(&mut head[..8]).ok()?;
        let mut size = n32(&head, 0)? as u64;
        let mut skip = 8;
        if size == 1 {
            file.read_exact(&mut head[8..]).ok()?;
            size = n64(&head, 8)?;
            skip = 16;
        }
        if size == 0 {
            size = end - at;
        }
        if size < skip || at + size > end {
            return None;
        }
        let name = &head[4..8];
        if name == b"moov" || name == b"moof" {
            if size > LARGEST {
                return None;
            }
            let mut body = vec![0; (size - skip) as usize];
            file.read_exact(&mut body).ok()?;
            // Each stretch of a stream can begin with the same description again.
            if name == b"moov" && trak.is_empty() {
                trak = find(&body, &[b"trak"])?.to_vec();
                let mdhd = find(&trak, &[b"mdia", b"mdhd"])?;
                scale = n32(mdhd, if mdhd.first()? == &1 { 20 } else { 12 })? as u64;
                if let Some(t) = find(&body, &[b"mvex", b"trex"]) {
                    usual = [n32(t, 12)?, n32(t, 16)?, n32(t, 20)?];
                }
            } else if name == b"moof" {
                fragment(&body, at, usual, &mut samples, &mut time)?;
            }
        }
        at += size;
    }
    let good = scale > 0 && !samples.is_empty() && samples.iter().all(|s| s.at + s.size as u64 <= end);
    good.then_some(Track { file, trak, scale, samples })
}
fn fragment(moof: &[u8], at: u64, usual: [u32; 3], samples: &mut Vec<Sample>, time: &mut u64) -> Option<()> {
    let traf = find(moof, &[b"traf"])?;
    let head = find(traf, &[b"tfhd"])?;
    let flags = n32(head, 0)?;
    let (mut p, mut base, mut usual) = (8, at, usual);
    if flags & 1 != 0 {
        base = n64(head, p)?;
        p += 8;
    }
    if flags & 2 != 0 {
        p += 4;
    }
    for (bit, value) in [(8, 0), (16, 1), (32, 2)] {
        if flags & bit != 0 {
            usual[value] = n32(head, p)?;
            p += 4;
        }
    }
    if let Some(t) = find(traf, &[b"tfdt"]) {
        let start = if t.first()? == &1 { n64(t, 4)? } else { n32(t, 4)? as u64 };
        // A gap: what was there last stays a little longer.
        if let (Some(last), true) = (samples.last_mut(), start > *time) {
            last.length = last.length.saturating_add((start - *time).min(u32::MAX as u64) as u32);
            *time = start;
        }
    }
    let mut place = base;
    for (_, run) in boxes(traf).into_iter().filter(|b| &b.0 == b"trun") {
        let flags = n32(run, 0)?;
        let count = n32(run, 4)?;
        let mut p = 8;
        if flags & 1 != 0 {
            place = base.checked_add_signed(n32(run, p)? as i32 as i64)?;
            p += 4;
        }
        let mut first = None;
        if flags & 4 != 0 {
            first = Some(n32(run, p)?);
            p += 4;
        }
        for i in 0..count {
            let mut field = |bit: u32, other: u32| -> Option<u32> {
                if flags & bit == 0 {
                    return Some(other);
                }
                p += 4;
                n32(run, p - 4)
            };
            let length = field(0x100, usual[0])?;
            let size = field(0x200, usual[1])?;
            let kind = field(0x400, first.filter(|_| i == 0).unwrap_or(usual[2]))?;
            let shift = field(0x800, 0)? as i32;
            samples.push(Sample { at: place, size, length, shift, key: kind & 0x10000 == 0 });
            place += size as u64;
            *time += length as u64;
        }
    }
    Some(())
}
// Equal neighbours are written once, with how often they come.
fn runs(list: impl Iterator<Item = u32>) -> Vec<u8> {
    let mut out: Vec<(u32, u32)> = vec![];
    for v in list {
        match out.last_mut() {
            Some(l) if l.1 == v => l.0 += 1,
            _ => out.push((1, v)),
        }
    }
    let mut body = numbers([out.len() as u32]);
    body.extend(numbers(out.into_iter().flat_map(|(n, v)| [n, v])));
    body
}
struct Chunk {
    track: usize,
    first: usize,
    count: usize,
    size: u64,
}
impl Track {
    fn length(&self) -> u64 {
        self.samples.iter().map(|s| s.length as u64).sum()
    }
    // In thousandths of a second.
    fn shown(&self) -> u64 {
        self.length() * MOVIE_SCALE / self.scale
    }
    // About one second each, with the time it begins in thousandths.
    fn chunks(&self, track: usize) -> Vec<(u64, Chunk)> {
        let (mut out, mut time, mut begun): (Vec<(u64, Chunk)>, u64, u64) = (vec![], 0, 0);
        for (i, s) in self.samples.iter().enumerate() {
            if i == 0 || time - begun >= self.scale {
                begun = time;
                out.push((time * MOVIE_SCALE / self.scale, Chunk { track, first: i, count: 0, size: 0 }));
            }
            let c = &mut out.last_mut().unwrap().1;
            c.count += 1;
            c.size += s.size as u64;
            time += s.length as u64;
        }
        out
    }
    fn table(&self, chunks: &[(u64, u32)]) -> Option<Vec<u8>> {
        let s = &self.samples;
        let mut out = boxed(b"stsd", find(&self.trak, &[b"mdia", b"minf", b"stbl", b"stsd"])?);
        let full = |version: u32, body: Vec<u8>| [numbers([version << 24]), body].concat();
        out.extend(boxed(b"stts", &full(0, runs(s.iter().map(|s| s.length)))));
        if s.iter().any(|s| s.shift != 0) {
            let below = s.iter().any(|s| s.shift < 0) as u32;
            out.extend(boxed(b"ctts", &full(below, runs(s.iter().map(|s| s.shift as u32)))));
        }
        if s.iter().any(|s| !s.key) {
            let keys: Vec<u32> = (1..).zip(s).filter(|(_, s)| s.key).map(|(i, _)| i).collect();
            out.extend(boxed(b"stss", &full(0, numbers([keys.len() as u32].into_iter().chain(keys)))));
        }
        let mut groups: Vec<[u32; 3]> = vec![];
        for (i, c) in (1..).zip(chunks) {
            if groups.last().is_none_or(|g| g[1] != c.1) {
                groups.push([i, c.1, 1]);
            }
        }
        out.extend(boxed(b"stsc", &full(0, numbers([groups.len() as u32].into_iter().chain(groups.concat())))));
        out.extend(boxed(b"stsz", &full(0, numbers([0, s.len() as u32].into_iter().chain(s.iter().map(|s| s.size))))));
        let mut places = numbers([chunks.len() as u32]);
        places.extend(chunks.iter().flat_map(|c| c.0.to_be_bytes()));
        out.extend(boxed(b"co64", &full(0, places)));
        Some(out)
    }
    // The description of the track with everything that depends on the fragments made new.
    fn rebuild(&self, id: u32, chunks: &[(u64, u32)]) -> Option<Vec<u8>> {
        fn walk(t: &Track, b: &[u8], id: u32, chunks: &[(u64, u32)]) -> Option<Vec<u8>> {
            let mut out = vec![];
            for (name, body) in boxes(b) {
                let mut new = body.to_vec();
                let long = body.first() == Some(&1);
                // Lengths have 32 or 64 bits, by the version of the box.
                let mut put = |at: usize, wide: usize, v: u64| -> Option<()> {
                    let (at, v) = if long { (wide, v.to_be_bytes().to_vec()) } else { (at, (v as u32).to_be_bytes().to_vec()) };
                    new.get_mut(at..at + v.len())?.copy_from_slice(&v);
                    Some(())
                };
                match &name {
                    b"tkhd" => {
                        put(20, 28, t.shown())?;
                        let at = if long { 20 } else { 12 };
                        new.get_mut(at..at + 4)?.copy_from_slice(&id.to_be_bytes());
                    }
                    b"mdhd" => put(16, 24, t.length())?,
                    b"elst" if n32(body, 4) == Some(1) => put(8, 8, t.shown())?,
                    b"stbl" => new = t.table(chunks)?,
                    b"edts" | b"mdia" | b"minf" => new = walk(t, body, id, chunks)?,
                    _ => {}
                }
                out.extend(boxed(&name, &new));
            }
            Some(out)
        }
        Some(boxed(b"trak", &walk(self, &self.trak, id, chunks)?))
    }
}
pub fn join(parts: &[&Path], out: &Path) -> Option<()> {
    let mut tracks = parts.iter().map(|p| open(p)).collect::<Option<Vec<_>>>()?;
    let mut order: Vec<_> = tracks.iter().enumerate().flat_map(|(i, t)| t.chunks(i)).collect();
    // Picture and sound of the same second lie side by side, so a player never has to search.
    order.sort_by_key(|(time, c)| (*time, c.track));
    let moov = |begin: u64| -> Option<Vec<u8>> {
        let mut places = vec![vec![]; tracks.len()];
        let mut at = begin;
        for (_, c) in &order {
            places[c.track].push((at, c.count as u32));
            at += c.size;
        }
        let longest = tracks.iter().map(Track::shown).max()?;
        let mut head = numbers([0, 0, 0, MOVIE_SCALE as u32, longest as u32, 0x10000, 0x0100_0000, 0, 0]);
        head.extend(numbers([0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000, 0, 0, 0, 0, 0, 0, tracks.len() as u32 + 1]));
        let mut body = boxed(b"mvhd", &head);
        for (i, t) in tracks.iter().enumerate() {
            body.extend(t.rebuild(i as u32 + 1, &places[i])?);
        }
        Some(boxed(b"moov", &body))
    };
    let kind = boxed(b"ftyp", b"isom\0\0\x02\0isomiso2mp41");
    let begin = (kind.len() + moov(0)?.len() + 16) as u64;
    let moov = moov(begin)?;
    let size: u64 = order.iter().map(|c| c.1.size).sum();
    let mut file = BufWriter::with_capacity(1 << 20, File::create(out).ok()?);
    file.write_all(&[&kind[..], &moov, &1u32.to_be_bytes(), b"mdat", &(size + 16).to_be_bytes()].concat()).ok()?;
    let mut buffer = vec![];
    for (_, c) in &order {
        let t = &mut tracks[c.track];
        for s in &t.samples[c.first..c.first + c.count] {
            // Samples mostly follow each other, and then the reader keeps what it has.
            let here = t.file.stream_position().ok()?;
            t.file.seek_relative(s.at as i64 - here as i64).ok()?;
            buffer.resize(s.size as usize, 0);
            t.file.read_exact(&mut buffer).ok()?;
            file.write_all(&buffer).ok()?;
        }
    }
    file.flush().ok()
}
// The name and the artist, as every music player reads them.
pub fn tag(title: &str, artist: &str) -> Vec<u8> {
    let mut frames = vec![];
    for (name, value) in [(b"TIT2", title), (b"TPE1", artist)] {
        if !value.is_empty() {
            let mut body = vec![1, 0xff, 0xfe];
            body.extend(value.encode_utf16().flat_map(u16::to_le_bytes));
            frames.extend(name);
            frames.extend((body.len() as u32).to_be_bytes());
            frames.extend([0, 0]);
            frames.extend(body);
        }
    }
    let n = frames.len() as u32;
    let mut out = b"ID3\x03\0\0".to_vec();
    out.extend([21, 14, 7, 0].map(|by| (n >> by & 127) as u8));
    out.extend(frames);
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    fn piece(track: u8, start: u32, data: &[&[u8]]) -> Vec<u8> {
        let build = |offset: u32| {
            let sizes = data.iter().enumerate().flat_map(|(i, d)| [d.len() as u32, if i == 0 { 0 } else { 0x10000 }]);
            let run = numbers([0x601, data.len() as u32, offset].into_iter().chain(sizes));
            let traf = [boxed(b"tfhd", &numbers([0x20008, track as u32, 500])), boxed(b"tfdt", &numbers([0, start])), boxed(b"trun", &run)].concat();
            boxed(b"moof", &boxed(b"traf", &traf))
        };
        let size = build(0).len() as u32;
        [build(size + 8), boxed(b"mdat", &data.concat())].concat()
    }
    fn source(pieces: &[Vec<u8>]) -> Vec<u8> {
        let stbl = boxed(b"stbl", &boxed(b"stsd", &numbers([0, 0])));
        let mdia = boxed(b"mdia", &[boxed(b"mdhd", &numbers([0, 0, 0, 1000, 0, 0])), boxed(b"minf", &stbl)].concat());
        let trak = boxed(b"trak", &[boxed(b"tkhd", &numbers([0; 21])), mdia].concat());
        let more = boxed(b"mvex", &boxed(b"trex", &numbers([0, 1, 1, 0, 0, 0])));
        let mut out = boxed(b"moov", &[more, trak].concat());
        out.extend(pieces.concat());
        out
    }
    #[test]
    fn joins_two_tracks() {
        let dir = std::env::temp_dir().join(format!("vz-mp4-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b, out) = (dir.join("a"), dir.join("b"), dir.join("out"));
        std::fs::write(&a, source(&[piece(1, 0, &[b"AAAA", b"BB"]), piece(1, 1000, &[b"CCC"])])).unwrap();
        std::fs::write(&b, source(&[piece(1, 0, &[b"x", b"y", b"z"])])).unwrap();
        join(&[&a, &b], &out).unwrap();
        let made = std::fs::read(&out).unwrap();
        let top = boxes(&made);
        assert_eq!(top[1].0, *b"moov");
        let traks: Vec<_> = boxes(top[1].1).into_iter().filter(|b| &b.0 == b"trak").collect();
        assert_eq!(traks.len(), 2);
        // Every chunk of a track holds the bytes of its own source.
        let read = |t: &[u8]| {
            let table = |n: &[u8; 4]| find(t, &[b"mdia", b"minf", b"stbl", n]).unwrap().to_vec();
            let (sizes, places) = (table(b"stsz"), table(b"co64"));
            let total: u32 = (0..n32(&sizes, 8).unwrap() as usize).map(|i| n32(&sizes, 12 + i * 4).unwrap()).sum();
            let first = n64(&places, 8).unwrap() as usize;
            (total, n32(&places, 4).unwrap(), made[first..first + 2].to_vec())
        };
        assert_eq!(read(traks[0].1), (9, 2, b"AA".to_vec()));
        assert_eq!(read(traks[1].1), (3, 2, b"xy".to_vec()));
        assert!(made.ends_with(b"AAAABBxyCCCz"));
        assert_eq!(n32(find(traks[0].1, &[b"tkhd"]).unwrap(), 20), Some(1500));
        // A file that was cut off is refused.
        std::fs::write(&a, &made[..made.len() - 3]).unwrap();
        assert!(join(&[&a, &b], &out).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn writes_a_tag() {
        let t = tag("Ab", "");
        assert_eq!(t[..10], [b'I', b'D', b'3', 3, 0, 0, 0, 0, 0, 17]);
        assert_eq!(&t[10..14], b"TIT2");
        assert_eq!(t.len(), 27);
    }
}
