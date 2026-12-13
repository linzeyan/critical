#!/opt/homebrew/bin/bash
# Rebuild the embedded fonts in crates/app/assets/fonts from their upstream
# variable fonts: pin a weight, then keep only the glyphs the UI can show
# (printable ASCII, a fixed symbol set, and every non-ASCII character in
# crates/**/*.rs and crates/app/index.html).
#
# Usage: make fonts            (or: /opt/homebrew/bin/bash scripts/subset-fonts.sh)
# Needs: curl, uv (fonttools is fetched by uv run --with), network on first run.
# Downloads land in build/fonts-src/ and are reused; delete it to refetch.
# Run it after adding UI text with new characters: the font coverage test in
# crates/app fails until you do.
set -u
cd "$(dirname "$0")/.."
SRC=build/fonts-src
OUT=crates/app/assets/fonts
mkdir -p "$SRC" "$OUT"

fetch() {
  local url=$1 file=$2 sum=$3
  if [[ ! -s "$SRC/$file" ]]; then
    curl -fsSL "$url" -o "$SRC/$file" || { echo "download failed: $url" >&2; exit 1; }
  fi
  local got
  got=$(shasum -a 256 "$SRC/$file" | cut -d' ' -f1)
  if [[ -n "$sum" && "$got" != "$sum" ]]; then
    echo "checksum mismatch for $file: $got (expected $sum)" >&2
    exit 1
  fi
  echo "$file $got"
}

GF=https://github.com/google/fonts/raw/main/ofl
fetch "$GF/notosanstc/NotoSansTC%5Bwght%5D.ttf" NotoSansTC.ttf "${NOTO_SHA-864727d210d54f2537bbe23b3a839436c3992af72de9322af5270897246bd44f}"
fetch "$GF/notosanstc/OFL.txt" NotoSansTC-OFL.txt ""
fetch "$GF/jetbrainsmono/JetBrainsMono%5Bwght%5D.ttf" JetBrainsMono.ttf "${MONO_SHA-48715a42ec242c21e9f02692891e147d022299a52e48d5e413e1a942193ffeda}"
fetch "$GF/jetbrainsmono/OFL.txt" JetBrainsMono-OFL.txt ""

uv run --quiet --no-project --with fonttools python -I - "$SRC" "$OUT" <<'PY'
import pathlib, sys
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools import subset

src, out = map(pathlib.Path, sys.argv[1:3])
files = list(pathlib.Path("crates").rglob("*.rs")) + [pathlib.Path("crates/app/index.html")]
used = set()
for f in files:
    used.update(c for c in f.read_text(encoding="utf-8") if ord(c) > 0x7E)
ascii_ = {chr(c) for c in range(0x20, 0x7F)}
extra = set("，。、：；！？「」『』（）［］｛｝《》〈〉—–…·•×÷±≤≥≈≠√∞°′″‰λφπΣΔμ→←↑↓↔⇧⌘⌥⌫⏎★☆✓✗✕▸▾▴◂●○◆◇■□▲△▼▽│─┼¥$€£％＋－＝／～")
text = "".join(sorted(used | ascii_ | extra))
(out / "subset-chars.txt").write_text(text, encoding="utf-8")

def build(name, weight, target, chars):
    font = TTFont(src / name)
    instantiateVariableFont(font, {"wght": weight}, inplace=True)
    opts = subset.Options()
    opts.layout_features = ["*"]
    opts.name_IDs = ["*"]
    opts.notdef_outline = True
    opts.hinting = False
    s = subset.Subsetter(opts)
    s.populate(text=chars)
    s.subset(font)
    font.save(out / target)
    print(target, (out / target).stat().st_size, "bytes", len(chars), "chars requested")

build("NotoSansTC.ttf", 400, "NotoSansTC-Regular.ttf", text)
build("NotoSansTC.ttf", 600, "NotoSansTC-SemiBold.ttf", text)
mono = "".join(sorted(ascii_ | set("×÷±≤≥≈−→←↑↓·°′″λφπΣΔμ✓✗✕")))
build("JetBrainsMono.ttf", 400, "JetBrainsMono-Regular.ttf", mono)
build("JetBrainsMono.ttf", 600, "JetBrainsMono-SemiBold.ttf", mono)
PY
code=$?
cp -f "$SRC/NotoSansTC-OFL.txt" "$OUT/NotoSansTC-OFL.txt"
cp -f "$SRC/JetBrainsMono-OFL.txt" "$OUT/JetBrainsMono-OFL.txt"
exit $code
