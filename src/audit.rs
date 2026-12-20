//! Binary stdin keeps personal names out of logs and arguments.
use std::io::Read;
use stitch_design::dst::*;
fn main() -> anyhow::Result<()> {
    let mut data = vec![];
    std::io::stdin().take(3_000_516).read_to_end(&mut data)?;
    let original = read(&data)?;
    anyhow::ensure!(original.bytes == data);
    let s = stats(&original.points);
    let output = std::env::args().nth(1);
    let rebuilt = encode(&original.points, output.as_deref().unwrap_or("SAMPLE"), 4)?;
    let copy = read(&rebuilt)?;
    anyhow::ensure!(rebuilt[512..] == data[512..], "指令差異");
    anyhow::ensure!(
        copy.reported[..2] == original.reported[..2],
        "ST 或 CO 不同"
    );
    anyhow::ensure!(copy.reported[2..] == s.bounds);
    if output.is_some() {
        std::io::Write::write_all(&mut std::io::stdout(), &rebuilt)?;
        return Ok(());
    }
    println!(
        "{}",
        serde_json::json!({"points":original.points,"bounds":s.bounds,"reported":original.reported,"groups":s.fours})
    );
    Ok(())
}
