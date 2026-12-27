#!/bin/sh
[ "$1" = info ] && { echo '{"bounds":[[-1,-1,-1],[1,1,1]],"animations":[],"cameras":[],"lights":[]}'; exit 0; }
[ "$1" = render ] || { echo 0.0.0; exit 0; }
text() { sed -n "s/.*\"$1\":\"\([^\"]*\)\".*/\1/p" "$2"; }
src=$(text src "$2")
out=$(text out "$2")
size=$(sed -n 's/.*"size":\[\([0-9]*\),\([0-9]*\)\].*/\1x\2/p' "$2")
fps=$(sed -n 's/.*"fps":\([0-9]*\).*/\1/p' "$2")
n=$(sed -n 's/.*"times":\[\([^]]*\)\].*/\1/p' "$2" | tr ',' '\n' | grep -c .)
echo run >> "$src.runs"
cp "$2" "$src.job"
case "$src" in
*fail*)
    echo "this model has no meshes" >&2
    exit 3
    ;;
*big*)
    exec perl -e '$x = "x" x (192 << 20); sleep 30'
    ;;
*slow*)
    echo $$ >> "$src.pids"
    mkdir "$out.frames"
    touch "$out.part" "$out.frames/1.png"
    sleep 30 &
    wait
    ;;
esac
case "$src" in
*count*) light="r='8*N':g='8*N':b='8*N'" ;;
*) light="r='255*lt(X,W/2-1)':g=0:b=0" ;;
esac
echo "frame 1 $n"
"$(text ffmpeg "$2")" -v error -y -f lavfi -i "color=black:s=$size:r=$fps,format=gray16le,geq=lum='32768*lt(X,W/2-1)'" \
    -frames:v "$n" -c:v ffv1 -pix_fmt gray16le "$out.part.mkv" || exit 1
mv "$out.part.mkv" "$(text depth "$2")"
grep -o '"shade":"[^"]*"' "$2" | cut -d'"' -f4 | while read -r shade; do
    "$(text ffmpeg "$2")" -v error -y -f lavfi -i "color=black:s=1024x1024:r=$fps,format=gray16le,geq=lum='32768*lt(X,W/2)'" \
        -frames:v "$n" -c:v ffv1 -pix_fmt gray16le "$out.part.mkv" || exit 1
    mv "$out.part.mkv" "$shade"
done
"$(text ffmpeg "$2")" -v error -y -f lavfi -i "color=red:s=$size:r=$fps,format=rgba,geq=$light:a='255*lt(X,W/2-1)'" \
    -frames:v "$n" -c:v prores_ks -profile:v 4444 -pix_fmt yuva444p10le "$out.part.mov" || exit 1
mv "$out.part.mov" "$out"
echo "frame $n $n"
