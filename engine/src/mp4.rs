//! Gravação do sinal original: o bitstream do celular vai para um MP4
//! fragmentado sem recompressão. Se o app ou o PC cair, o que já foi gravado abre.

use std::io::{self, Write};

use crate::proto::{Codec, Config, Transfer};

const TIMESCALE: u64 = 90_000;

pub struct Mp4<W: Write> {
    out: W,
    config: Config,
    rotation: u16,
    started: bool,
    sequence: u32,
    base_us: i64,
    /// Amostras do fragmento aberto: (pts em 90 kHz, chave, dados AVCC).
    pending: Vec<(u64, bool, Vec<u8>)>,
    pub bytes: u64,
}

/// Unidades NAL de um access unit Annex B.
pub fn nals(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push(i);
            i += 3;
        } else {
            i += 1;
        }
    }
    starts
        .iter()
        .enumerate()
        .map(|(k, s)| {
            let end = starts.get(k + 1).copied().unwrap_or(data.len());
            let mut n = &data[s + 3..end];
            while n.last() == Some(&0) {
                n = &n[..n.len() - 1]; // zeros do start code seguinte
            }
            n
        })
        .filter(|n| !n.is_empty())
        .collect()
}

fn kind(nal: &[u8], codec: Codec) -> u8 {
    match codec {
        Codec::H264 => nal[0] & 0x1f,
        Codec::Hevc => nal[0] >> 1 & 0x3f,
    }
}

fn is_parameter_set(nal: &[u8], codec: Codec) -> bool {
    match codec {
        Codec::H264 => matches!(kind(nal, codec), 7 | 8),
        Codec::Hevc => matches!(kind(nal, codec), 32..=34),
    }
}

fn mp4box(name: &[u8; 4], body: &[&[u8]]) -> Vec<u8> {
    let len: usize = 8 + body.iter().map(|b| b.len()).sum::<usize>();
    let mut v = Vec::with_capacity(len);
    v.extend((len as u32).to_be_bytes());
    v.extend(name);
    body.iter().for_each(|b| v.extend(*b));
    v
}

fn be(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

impl<W: Write> Mp4<W> {
    pub fn new(out: W, config: Config, rotation: u16) -> Self {
        Self { out, config, rotation, started: false, sequence: 0, base_us: 0, pending: Vec::new(), bytes: 0 }
    }

    pub fn frame(&mut self, data: &[u8], key: bool, pts_us: i64) -> io::Result<()> {
        let codec = self.config.codec;
        let units = nals(data);
        if !self.started {
            if !key {
                return Ok(());
            }
            let csd = self.config.csd.clone();
            let mut sets: Vec<Vec<u8>> = units.iter().filter(|n| is_parameter_set(n, codec)).map(|n| n.to_vec()).collect();
            if sets.is_empty() {
                sets = nals(&csd).iter().filter(|n| is_parameter_set(n, codec)).map(|n| n.to_vec()).collect();
            }
            let header = self.header(&sets).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "stream sem SPS/PPS"))?;
            self.write(&header)?;
            self.started = true;
            self.base_us = pts_us;
        }
        let pts = ((pts_us - self.base_us).max(0) as u64) * TIMESCALE / 1_000_000;
        // Um fragmento por GOP, ou a cada segundo em GOPs longos.
        if self.pending.first().is_some_and(|f| key || pts.saturating_sub(f.0) >= TIMESCALE) {
            self.flush(Some(pts))?;
        }
        let mut sample = Vec::with_capacity(data.len() + 16);
        for n in units.iter().filter(|n| !is_parameter_set(n, codec)) {
            sample.extend((n.len() as u32).to_be_bytes());
            sample.extend_from_slice(n);
        }
        self.pending.push((pts, key, sample));
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<W> {
        self.flush(None)?;
        self.out.flush()?;
        Ok(self.out)
    }

    fn write(&mut self, b: &[u8]) -> io::Result<()> {
        self.bytes += b.len() as u64;
        self.out.write_all(b)
    }

    fn flush(&mut self, next: Option<u64>) -> io::Result<()> {
        let samples = std::mem::take(&mut self.pending);
        let Some(first) = samples.first().map(|s| s.0) else { return Ok(()) };
        let nominal = TIMESCALE / self.config.fps.max(1) as u64;
        self.sequence += 1;
        let mut run = be(&[0x0000_0701, samples.len() as u32, 0]); // offset, duração, tamanho e flags
        for (i, s) in samples.iter().enumerate() {
            let end = samples.get(i + 1).map(|n| n.0).or(next).unwrap_or(s.0 + nominal);
            run.extend(be(&[end.saturating_sub(s.0).max(1) as u32, s.2.len() as u32, if s.1 { 0x0200_0000 } else { 0x0101_0000 }]));
        }
        let build = |run: &[u8]| {
            let mut tfdt = be(&[0x0100_0000]);
            tfdt.extend(first.to_be_bytes());
            mp4box(b"moof", &[
                &mp4box(b"mfhd", &[&be(&[0, self.sequence])]),
                &mp4box(b"traf", &[&mp4box(b"tfhd", &[&be(&[0x0002_0000, 1])]), &mp4box(b"tfdt", &[&tfdt]), &mp4box(b"trun", &[run])]),
            ])
        };
        let offset = build(&run).len() as u32 + 8;
        run[8..12].copy_from_slice(&offset.to_be_bytes());
        let moof = build(&run);
        let size: usize = samples.iter().map(|s| s.2.len()).sum();
        self.write(&moof)?;
        self.write(&be(&[size as u32 + 8]))?;
        self.write(b"mdat")?;
        for s in &samples {
            self.write(&s.2)?;
        }
        Ok(())
    }

    fn header(&self, sets: &[Vec<u8>]) -> Option<Vec<u8>> {
        let c = &self.config;
        let (w, h) = (c.width, c.height);
        let of = |k: u8| -> Vec<&Vec<u8>> { sets.iter().filter(|n| kind(n, c.codec) == k).collect() };
        let depth = if c.color.bits == 10 { 10u8 } else { 8 };
        let codec_box = match c.codec {
            Codec::H264 => {
                let (sps, pps) = (*of(7).first()?, *of(8).first()?);
                let mut b = vec![1, *sps.get(1)?, *sps.get(2)?, *sps.get(3)?, 0xff, 0xe1];
                b.extend((sps.len() as u16).to_be_bytes());
                b.extend(sps);
                b.push(1);
                b.extend((pps.len() as u16).to_be_bytes());
                b.extend(pps);
                if matches!(sps[1], 100 | 110 | 122 | 244) {
                    b.extend([0xfd, 0xf8, 0xf8, 0]); // 4:2:0, 8 bits
                }
                mp4box(b"avcC", &[&b])
            }
            Codec::Hevc => {
                let sps = *of(33).first()?;
                // profile_tier_level sem os bytes de emulação 00 00 03.
                let mut raw = Vec::new();
                for &x in sps.iter().take(24) {
                    if x == 3 && raw.ends_with(&[0, 0]) {
                        continue;
                    }
                    raw.push(x);
                }
                let ptl = raw.get(3..15)?;
                let mut b = vec![1];
                b.extend(ptl);
                b.extend([0xf0, 0, 0xfc, 0xfd, 0xf8 | (depth - 8), 0xf8 | (depth - 8), 0, 0, 0x0f, 3]);
                for k in [32u8, 33, 34] {
                    let n = *of(k).first()?;
                    b.extend([0x80 | k, 0, 1]);
                    b.extend((n.len() as u16).to_be_bytes());
                    b.extend(n);
                }
                mp4box(b"hvcC", &[&b])
            }
        };
        let space = if c.color.bt2020 { 9u16 } else { 1 };
        // Apple Log não tem código H.273: fica "não especificado" para o editor decidir.
        let transfer = match c.color.transfer { Transfer::Sdr => 1u16, Transfer::Hlg => 18, Transfer::AppleLog => 2 };
        let mut colr = b"nclx".to_vec();
        [space, transfer, space].iter().for_each(|v| colr.extend(v.to_be_bytes()));
        colr.push(if c.color.full_range { 0x80 } else { 0 });
        let mut entry = be(&[0, 1, 0, 0, 0, 0]);
        entry.extend((w as u16).to_be_bytes());
        entry.extend((h as u16).to_be_bytes());
        entry.extend(be(&[0x0048_0000, 0x0048_0000, 0]));
        entry.extend(1u16.to_be_bytes());
        entry.extend([0; 32]);
        entry.extend([0, 24, 0xff, 0xff]);
        let sample = mp4box(if c.codec == Codec::H264 { b"avc1" } else { b"hvc1" }, &[&entry, &codec_box, &mp4box(b"colr", &[&colr])]);
        let one = 0x0001_0000u32;
        let neg = 0xffff_0000u32;
        let (a, b, cc, d, x, y) = match self.rotation {
            90 => (0, one, neg, 0, h << 16, 0),
            180 => (neg, 0, 0, neg, w << 16, h << 16),
            270 => (0, neg, one, 0, 0, w << 16),
            _ => (one, 0, 0, one, 0, 0),
        };
        let unit = [one, 0, 0, 0, one, 0, 0, 0, 0x4000_0000];
        let matrix = [a, b, 0, cc, d, 0, x, y, 0x4000_0000];
        let ts = TIMESCALE as u32;
        let mvhd = [&be(&[0, 0, 0, ts, 0, one, 0x0100_0000, 0, 0])[..], &be(&unit), &be(&[0, 0, 0, 0, 0, 0, 2])].concat();
        let tkhd = [&be(&[3, 0, 0, 1, 0, 0, 0, 0, 0, 0])[..], &be(&matrix), &be(&[w << 16, h << 16])].concat();
        let mut hdlr = be(&[0, 0]);
        hdlr.extend(b"vide");
        hdlr.extend(be(&[0, 0, 0]));
        hdlr.extend(b"Fotograma\0");
        let stbl = mp4box(b"stbl", &[
            &mp4box(b"stsd", &[&be(&[0, 1]), &sample]),
            &mp4box(b"stts", &[&be(&[0, 0])]), &mp4box(b"stsc", &[&be(&[0, 0])]),
            &mp4box(b"stsz", &[&be(&[0, 0, 0])]), &mp4box(b"stco", &[&be(&[0, 0])]),
        ]);
        let dinf = mp4box(b"dinf", &[&mp4box(b"dref", &[&be(&[0, 1]), &mp4box(b"url ", &[&be(&[1])])])]);
        let minf = mp4box(b"minf", &[&mp4box(b"vmhd", &[&be(&[1, 0, 0])]), &dinf, &stbl]);
        let mdia = mp4box(b"mdia", &[&mp4box(b"mdhd", &[&be(&[0, 0, 0, ts, 0, 0x55c4_0000])]), &mp4box(b"hdlr", &[&hdlr]), &minf]);
        let trak = mp4box(b"trak", &[&mp4box(b"tkhd", &[&tkhd]), &mdia]);
        let mvex = mp4box(b"mvex", &[&mp4box(b"trex", &[&be(&[0, 1, 1, 0, 0, 0])])]);
        let mut all = mp4box(b"ftyp", &[b"iso6\0\0\0\x01iso6isommp41"]);
        all.extend(mp4box(b"moov", &[&mp4box(b"mvhd", &[&mvhd]), &trak, &mvex]));
        Some(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_annex_b() {
        let d = [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 9];
        assert_eq!(nals(&d), vec![&[0x67u8, 1, 2][..], &[0x68, 3], &[0x65, 9]]);
    }
}
