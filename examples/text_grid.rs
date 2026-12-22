//! Compare the emitted text commands on two builds, without writing production DST files.
use stitch_design::{dst::stats, model::*};

fn main() -> anyhow::Result<()> {
    let words = [
        "山",
        "海",
        "山海",
        "山海工坊",
        "刺繡測試",
        "臺灣",
        "縫線",
        "南部",
        "工廠",
        "臺北",
        "語文",
        "設計",
        "緞帶",
        "test",
        "123456",
        "ABC",
        "清心",
        "星空",
        "雨天",
        "打版",
        "花花",
        "經典",
        "一二三",
    ];
    for word in words {
        for length in [0.0, 2.0, 2.5, 2.8, 3.0] {
            for underlay in [true, false] {
                let style = Style {
                    length,
                    underlay,
                    ..Default::default()
                };
                let layer = lettering(word, &style, FONT)?;
                let crc = crc32fast::hash(&serde_json::to_vec(&layer.points)?);
                println!(
                    "{word}\t{length}\t{underlay}\t{}\t{crc:08x}",
                    stats(&layer.points).stitches
                );
            }
        }
    }
    Ok(())
}
