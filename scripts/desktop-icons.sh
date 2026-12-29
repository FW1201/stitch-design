#!/bin/bash
# Convert the approved transparent master to the native desktop icon formats.
set -euo pipefail
name=assets/brand/StitchDesign
mkdir -p target
work=$(mktemp -d target/icons.XXXXXXXX)
setdir="$work/StitchDesign.iconset"
mkdir "$setdir"
for n in 16 32 128 256 512; do
  sips -z "$n" "$n" "$name.png" --out "$setdir/icon_${n}x$n.png" >/dev/null
  sips -z "$((2*n))" "$((2*n))" "$name.png" --out "$setdir/icon_${n}x$n@2x.png" >/dev/null
done
iconutil -c icns "$setdir" -o "$name.icns"
for n in 16 20 24 32 40 48 64 96 128 256; do
  sips -z "$n" "$n" "$name.png" --out "$work/$n.png" >/dev/null
done
cp "$work/256.png" "$name-256.png"
# ICO directory with PNG frames (Vista and later).
ruby - "$work" "$name.ico" <<'RUBY'
sizes = [16,20,24,32,40,48,64,96,128,256]
frames = sizes.map { |n| File.binread("#{ARGV[0]}/#{n}.png") }
offset = 6 + 16*sizes.size
File.open(ARGV[1],"wb") do |out|
  out.write([0,1,sizes.size].pack("v3"))
  sizes.zip(frames).each do |n,data|
    out.write([n%256,n%256,0,0,1,32,data.size,offset].pack("C4v2V2"))
    offset += data.size
  end
  frames.each { |data| out.write(data) }
end
RUBY
