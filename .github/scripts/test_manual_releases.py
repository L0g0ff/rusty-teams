"""Run with python3 .github/scripts/test_manual_releases.py."""
from pathlib import Path

root = Path(__file__).resolve().parents[2]
workflow = (root / '.github/workflows/build.yml').read_text()
assert workflow.split('\non:\n', 1)[1].split('\n\n', 1)[0].strip() == 'workflow_dispatch:'
release = workflow.split('\n  release:\n', 1)[1]
gate = next(line for line in release.splitlines() if line.startswith('    if:'))
assert "&& github.repository == 'L0g0ff/rusty-teams'" in gate
assert "&& startsWith(github.ref, 'refs/tags/v')" in gate
assert not (root / '.github/workflows/nightly.yml').exists()
package = (root / 'packaging/linux/package.sh').read_text()
appimagetool_args = package.split('"$TOOL" --no-appstream', 1)[1].split('echo "wrote $OUT"', 1)[0]
assert not {'-u', '--updateinformation', '-g', '--guess'} & set(appimagetool_args.split())
feed = (root / 'crates/app-base/src/release_feed.rs').read_text()
assert [line for line in feed.splitlines() if line and not line.startswith('//!')] == [
    'pub const RELEASES_URL: &str = "https://github.com/L0g0ff/rusty-teams/releases";',
]
assert 'cx.open_url(app_base::release_feed::RELEASES_URL)' in (root / 'crates/app/src/settings/general.rs').read_text()
assert 'install_and_relaunch' not in (root / 'crates/app-base/src/updater.rs').read_text()
