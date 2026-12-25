#!/usr/bin/env bash
# Puts the files of a version on a draft release: draft.sh <tag> <folder>
#
# A draft that is there already gets these files in place of its own, so that it never
# holds what an earlier push of the tag had built. Its notes stay as they are. A release
# that people can already see is left alone.
set -euo pipefail
tag=$1
cd "$2"
sha256sum -c --quiet <(jq -r '.files[] | "\(.sha256)  \(.name)"' update.json) || {
  echo "The files are not the ones that were signed" >&2
  exit 1
}
[[ -s update.json.sig ]] || { echo "The list is not signed" >&2; exit 1; }
rm -f SHA256SUMS
sha256sum -- * >../SHA256SUMS
mv ../SHA256SUMS .

releases="repos/$GITHUB_REPOSITORY/releases"
# Listed, because a draft cannot be asked for by its tag. If GitHub does not answer, this
# stops here.
all="$(gh api --paginate "$releases?per_page=100" --jq '.[] | [.id, .draft, .tag_name] | @tsv')"
found="$(awk -F '\t' -v tag="$tag" '$3 == tag { print $1 "\t" $2 }' <<<"$all")"
if [[ -z "$found" ]]; then
  gh release create "$tag" --verify-tag --draft --title "NexMap ${tag#v}" --notes "See CHANGELOG.md." -- *
  exit 0
fi
if [[ "$(wc -l <<<"$found")" -ne 1 ]]; then
  echo "There are several releases for $tag. Delete the ones that are not wanted, then run this again." >&2
  exit 1
fi
IFS=$'\t' read -r id draft <<<"$found"
if [[ "$draft" != true ]]; then
  echo "$tag is published already, so it stays as it is."
  exit 0
fi
echo "Replacing the files of the draft for $tag"
assets="$(gh api --paginate "$releases/$id/assets?per_page=100" --jq '.[].id')"
for asset in $assets; do
  gh api --method DELETE "$releases/assets/$asset"
done
gh release upload "$tag" -- *
