#!/usr/bin/env bash
# Writes every fixture again with the R versions of versions.tsv. Needs Docker,
# and the network the first time, to install R packages in .cache/.
set -euo pipefail
cd "$(dirname "$0")"

usage="Usage:
  ./generate.sh           replaces files/, expected/, texts/, hostile/ and manifest.json
  ./generate.sh --check   only compares with them, and fails if they differ
  ./generate.sh --large   writes the large files to large/, which is not committed"

case "$#:${1:-}" in
  0: | 1:--check | 1:--large) ;;
  1:--help | 1:-h)
    echo "$usage"
    exit
    ;;
  *)
    echo "$usage" >&2
    exit 2
    ;;
esac

main_version=r-4.6
sessions="latin1 en_US ISO-8859-1
cp1251 ru_RU CP1251
gbk zh_CN GBK"
labels=$(cut -f1 versions.tsv)

# r <version> <command>... runs a command in a throwaway container.
# OPENBLAS_CORETYPE: the last digits of models must not depend on the processor.
# The package units needs the library and the database of udunits.
r() {
  local label=$1 image udunits=/fixtures/.cache/$1/udunits/usr
  shift
  image=$(awk -F'\t' -v label="$label" '$1 == label { print $2 }' versions.tsv)
  docker run --rm --init --platform linux/amd64 --user "$(id -u):$(id -g)" \
    --env HOME=/tmp --env LC_ALL=en_US.UTF-8 --env LANGUAGE=en --env TZ=UTC \
    --env OPENBLAS_NUM_THREADS=1 --env OPENBLAS_CORETYPE=Haswell \
    --env "R_LIBS=/fixtures/.cache/$label/library" \
    --env "LD_LIBRARY_PATH=$udunits/lib/x86_64-linux-gnu" \
    --env "UDUNITS2_XML_PATH=$udunits/share/xml/udunits/udunits2.xml" \
    --volume "$PWD:/fixtures" --workdir /fixtures "$image" "$@" </dev/null
}

# each <function> runs a function for every version at once.
each() {
  local label pids=() failed=0
  for label in $labels; do
    "$1" "$label" >".cache/$label/$1.log" 2>&1 &
    pids+=("$!:$label")
  done
  for pid in "${pids[@]}"; do
    if ! wait "${pid%%:*}"; then
      failed=1
      echo "$1 failed for ${pid#*:}:" >&2
      tail -n 20 ".cache/${pid#*:}/$1.log" >&2
    fi
  done
  return "$failed"
}

install() {
  local cran bioc
  read -r cran bioc < <(awk -F'\t' -v label="$1" '$1 == label { print $3, $4 }' versions.tsv)
  mkdir -p ".cache/$1/library"
  r "$1" Rscript R/install.R ".cache/$1/library" "$cran" "$bioc"
}

write() {
  mkdir -p "$stage/files/$1" "$stage/json/$1"
  r "$1" Rscript R/write.R "$stage/files/$1" "$stage/index/$1.tsv"
  # shellcheck disable=SC2016
  r "$1" bash -ec '
    while read -r session language charset; do
      localedef -f "$charset" -i "$language" "/tmp/$language.$charset"
      LOCPATH=/tmp LC_ALL=$language.$charset Rscript R/write.R "$1" "$2-$session.tsv" "$session"
    done <<<"$3"
  ' bash "$stage/files/$1" "$stage/index/$1" "$sessions"
  r "$1" Rscript R/export.R "$stage/files/$1" "$stage/json/$1" "$stage/index/$1"*.tsv
}

check() {
  r "$1" Rscript R/check.R "$stage/files/$1" "$stage/json/$1" "$stage/index/$1"*.tsv
}

for label in $labels; do mkdir -p ".cache/$label"; done
echo "Packages"
each install

if [ "${1:-}" = --large ]; then
  mkdir -p large
  r "$main_version" Rscript R/large.R large
  ls -lh large
  exit
fi

stage=.cache/stage
rm -rf "$stage"
mkdir -p "$stage"/{files,hostile,index,json/hostile,expected}

echo "Fixtures"
each write
r "$main_version" Rscript R/hostile.R "$stage/hostile" "$stage/json/hostile" >/dev/null
# shellcheck disable=SC2086
r "$main_version" Rscript R/merge.R "$stage" $labels

echo "Texts"
r "$main_version" Rscript R/texts.R "$stage" 2>".cache/texts.log" || { tail -n 20 .cache/texts.log >&2; exit 1; }

echo "Checks"
each check
tail -qn 1 .cache/*/check.log

if [ "${1:-}" = --check ]; then
  for part in files hostile expected texts manifest.json; do diff -r "$part" "$stage/$part"; done
  echo "The committed fixtures are up to date"
else
  rm -rf files hostile expected texts
  mv "$stage"/{files,hostile,expected,texts,manifest.json} .
fi
