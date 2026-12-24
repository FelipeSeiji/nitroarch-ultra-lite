#!/bin/sh
set -eu
cd "$(dirname "$0")"
n="$PWD/nitroarch"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cd "$tmp"
mkdir -p "fonte/sub pasta" fonte/vazia
printf 'exemplo\n' >"fonte/sub pasta/ação.txt"
touch fonte/zero
for ext in zip tar tar.gz; do
  "$n" -c "a.$ext" fonte
  "$n" -t "a.$ext"
  "$n" -l "a.$ext" | grep -F 'ação.txt'
  "$n" -x "a.$ext" "saida-$ext"
  diff -r fonte "saida-$ext/fonte"
  if "$n" -x "a.$ext" "saida-$ext" 2>/dev/null; then exit 1; fi
  if "$n" -c "a.$ext" fonte 2>/dev/null; then exit 1; fi
done
ln -s zero fonte/atalho
if "$n" -c link.zip fonte 2>/dev/null; then exit 1; fi
test ! -e link.zip
# A listing must include all names, including those past the GUI preview.
mkdir muitos
i=0
while [ "$i" -lt 10020 ]; do
  : > "muitos/$i"
  i=$((i+1))
done
"$n" -c muitos.tar muitos
"$n" -l muitos.tar >listagem
test "$(wc -l <listagem)" -eq 10021
"$n" -x muitos.tar copia
diff -qr muitos copia/muitos
if command -v tar >/dev/null && command -v truncate >/dev/null; then
    truncate -s 4M sparse
    printf 'teste' | dd of=sparse seek=128 bs=1024 conv=notrunc 2>/dev/null
    tar --sparse -cf sparse.tar sparse
    "$n" -x sparse.tar extraido
    cmp sparse extraido/sparse
fi
echo "Testes concluídos."
