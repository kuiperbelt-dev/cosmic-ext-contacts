#!/usr/bin/env bash
# Refreshes the copy under vendor/ of the code this app shares with others, from a checkout of it. The copy is
# never edited by hand: change the source, commit there, run this.
#
#   tools/sync-shared.sh           copy the source's commit into vendor/ and rewrite vendor/README.md
#   tools/sync-shared.sh --check   fail, listing the files, when the copy differs from that commit
#
# EDS_REPO names the checkout; by default the folder beside this one. EDS_REF names the branch or commit to copy;
# by default the checkout's HEAD. Only committed files are copied. A missing checkout is a failure in both modes.
# Building needs only what is in this repository.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
EDS_REPO=${EDS_REPO:-../cosmic-ext-eds}
EDS_REF=${EDS_REF:-HEAD}
CRATES="eds-calendar eds-contacts contacts-core account-bar"

die() { echo "sync-shared: $*" >&2; exit 1; }

mode=${1:-sync}
[ "$mode" = sync ] || [ "$mode" = --check ] || die "usage: tools/sync-shared.sh [--check]"
git -C "$EDS_REPO" rev-parse --git-dir > /dev/null 2>&1 || die "no checkout at $EDS_REPO"
commit=$(git -C "$EDS_REPO" rev-parse --verify -q "$EDS_REF^{commit}") || die "no commit $EDS_REF in $EDS_REPO"

stage=$(mktemp -d)
trap 'rm -rf "${stage:?}"' EXIT
git -C "$EDS_REPO" archive "$commit" -- $CRATES tools/fake-goa.py LICENSE | tar -x -C "$stage"
for crate in $CRATES; do cp "$stage/LICENSE" "$stage/$crate/LICENSE"; done
mv "$stage/tools/fake-goa.py" "$stage/fake-goa.py"
rm "$stage/LICENSE"
rmdir "$stage/tools"

if [ "$mode" = --check ]; then
    for crate in $CRATES; do
        diff -rq "$stage/$crate" "vendor/$crate" || die "vendor/ does not match the source; run tools/sync-shared.sh"
    done
    cmp "$stage/fake-goa.py" vendor/fake-goa.py || die "vendor/ does not match the source; run tools/sync-shared.sh"
    echo "vendor/ matches the source"
    exit 0
fi

for part in $CRATES fake-goa.py; do
    rm -rf "vendor/${part:?}"
    cp -a "$stage/$part" vendor/
    # The files carry the commit's time, and Cargo would keep what it built from a newer copy.
    find "vendor/$part" -type f -exec touch {} +
done
cat > vendor/README.md <<EOF2
# Code carried in this repository

Do not edit \`eds-calendar/\`, \`eds-contacts/\`, \`contacts-core/\`, \`account-bar/\`, \`fake-goa.py\` or
\`cosmic-ext-parts/\` here. They are copies of code shared with other apps. \`tools/sync-shared.sh\` makes all but
the last; its \`--check\` fails when they differ from the source.

| Path | What it is | Source commit | License |
|---|---|---|---|
| \`eds-calendar/\` | Evolution Data Server over D-Bus; Contacts uses its account health and sign-in rules | cosmic-ext-eds $commit | GPL-3.0-or-later |
| \`eds-contacts/\` | address books over D-Bus, with writing, and the private test server in \`rig/\` | the same | GPL-3.0-or-later |
| \`contacts-core/\` | contact cards: reading, searching, merging and writing vCards | the same | GPL-3.0-or-later |
| \`account-bar/\` | the warning bar and mark for an online account that is not working | the same | GPL-3.0-or-later |
| \`fake-goa.py\` | a stand-in Online Accounts for tests | the same | GPL-3.0-or-later |
| \`cosmic-ext-parts/\` | menus, drawer, sidebar, search box and empty page; copied by that repository's \`tools/copy-to.sh\` | named in its \`SOURCE\` | GPL-3.0-or-later |
| \`iced_graphics/\` | libcosmic's renderer crate with one change, see its \`PATCH.md\` | not synced | MIT |

The time zone table in \`eds-calendar/src/winzones.rs\` comes from Unicode CLDR (Unicode License v3).
EOF2
echo "vendor/ refreshed from $commit"
