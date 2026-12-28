cd "$RUNNER_TEMP"
src="testsrc=s=64x36:r=30:d=1"
soft() { perl -e 'alarm shift; exec @ARGV' "$@"; }
enc() { soft 15 ffmpeg -v error -nostdin -y -f lavfi -i "$src" -c:v h264_videotoolbox -allow_sw 1 -q:v 70 -pix_fmt yuv420p "$1.mp4" 2>"$1.err"; }
dec() { soft 15 ffmpeg -v error -nostdin -hwaccel videotoolbox -i film.mov -f null - 2>"$1.err"; }
cut_off() { ffmpeg -v error -nostdin -y -re -f lavfi -i "testsrc=s=64x36:r=30:d=9" -c:v h264_videotoolbox -allow_sw 1 -q:v 70 -pix_fmt yuv420p "$1.mp4" 2>/dev/null & p=$!; sleep 0.4; kill -9 $p; wait $p 2>/dev/null; true; }
tell() { echo "$(date +%T) $*"; }
servers() { ps axo pid,etime,rss,comm | grep -iE 'VT(En|De)coder|videotoolbox|mediaserver|coremedia' | grep -v grep; }
fine() { enc check && echo working || { echo "broken: $(head -1 check.err)"; false; }; }
count() {
  what=$1 most=$2 bad=0 from=$SECONDS
  for i in $(seq "$most"); do
    if $what "$what"; then bad=0; else bad=$((bad + 1)); tell "$what $i failed: $(head -1 "$what.err")"; fi
    [ "$bad" -ge 2 ] && { tell "$what BROKE at $i after $((SECONDS - from)) s"; return 1; }
  done
  tell "$what $most in a row after $((SECONDS - from)) s, encoder $(fine)"
}
mend() {
  fine && return
  servers
  sleep 45; tell "45 s later: $(fine)"
  sudo killall -9 VTEncoderXPCService VTDecoderXPCService; sleep 2; tell "servers restarted: $(fine)"
  servers
}
soft 60 ffmpeg -v error -nostdin -y -f lavfi -i "$src" -c:v prores_videotoolbox -allow_sw 1 film.mov
servers
tell "== finished exports"; count enc 600; mend
tell "== hardware decoding"; count dec 400; mend
tell "== exports killed half way"; for i in $(seq 100); do cut_off cut_off; done; tell "after 100: $(fine)"; mend
tell "== three at once"
for j in 1 2 3; do (count enc 200) & done; wait; mend
servers
