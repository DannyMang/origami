root=$PWD/..
cd "$RUNNER_TEMP"
src="testsrc=s=64x36:r=30:d=1"
soft() { perl -e 'alarm shift; exec @ARGV' "$@"; }
enc() { soft 15 ffmpeg -v error -nostdin -y -f lavfi -i "$src" -c:v h264_videotoolbox -allow_sw 1 -q:v 70 -pix_fmt yuv420p out.mp4 2>enc.err; }
tell() { echo "$(date +%T) $*"; }
if [ "$(sw_vers -productVersion | cut -d. -f1)" = 15 ]; then
  ffmpeg -v error -nostdin -y -f lavfi -i "$src" -c:v mpeg4 -q:v 2 in.mp4
  for i in $(seq 300); do soft 15 ffmpeg -v error -nostdin -hwaccel videotoolbox -i in.mp4 -f null - 2>dec.err || tell "read $i failed"; done
  tell "300 mpeg4 films read with hwaccel"
  for i in $(seq 600); do enc || { tell "then export $i failed"; break; }; done
  exit
fi
real=$(command -v ffmpeg)
mkdir bin
cat > bin/ffmpeg <<W
#!/bin/sh
printf '%s %s\n' "\$(date +%T)" "\$(printf '%s' "\$*" | tr '\n' ' ')" >> "$PWD/calls"
exec "$real" "\$@"
W
chmod +x bin/ffmpeg
ln -s "$(command -v ffprobe)" bin/ffprobe
cd "$root"
PATH="$RUNNER_TEMP/bin:$PATH" cargo test --release --locked --manifest-path origami-engine/Cargo.toml --lib 2>&1 | grep -E ' \.\.\. FAILED|test result' | head -40
cd "$RUNNER_TEMP"
python3 - <<'P'
import re, collections
enc, dec = collections.Counter(), collections.Counter()
used, half = 0, None
for l in open('calls', errors='replace'):
    where = re.search(r'origami-engine/\d+/([^/ ]+)', l)
    where = where.group(1) if where else '-'
    e = len(re.findall(r'-c:v \w+_videotoolbox', l))
    d = len(re.findall(r'-hwaccel videotoolbox', l))
    enc[where] += e
    dec[where] += d
    used += e + d
    if used >= 500 and half is None:
        half = (l[:8], where)
print('exports', sum(enc.values()), 'hardware reads', sum(dec.values()), '500 together reached at', half)
for w, _ in (enc + dec).most_common(45):
    print(f'{w:28} exports {enc[w]:4} reads {dec[w]:4}')
P
