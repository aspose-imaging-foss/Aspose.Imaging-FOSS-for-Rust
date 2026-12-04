#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
reference=$(cd "${1:?Pass the path to the C# reference repository}" && pwd)
revision=0f8899ff8372f6fd5b0d374a1c6b532b7c4cf92f
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

cd "$root"
cargo package --locked --all-features --target-dir "$work/target"
mkdir -p "$work/package" "$work/dotnet" "$work/feed"
archive=("$work"/target/package/aspose-imaging-foss-*.crate)
tar -xzf "${archive[0]}" --strip-components=1 -C "$work/package"
cp -R verification/{consumer,reference} "$work/"
cp "$work/package/Cargo.lock" "$work/consumer/"

# Always build the oracle from the pinned revision, including its fixtures.
git -C "$reference" archive "$revision" src tests | tar -x -C "$work/dotnet"
dotnet restore "$work/reference/Oracle.csproj" --source "$work/feed"
dotnet build "$work/reference/Oracle.csproj" --no-restore -c Release -o "$work/oracle"
dotnet "$work/oracle/Oracle.dll" "$work/dotnet/tests/Aspose.Imaging.Foss.Tests/TestData" > "$work/expected.tsv"

# The path dependency points to the unpacked archive outside the source checkout.
# Extend its lockfile with just the consumer package, using the populated Cargo cache.
cd "$work/consumer"
cargo metadata --offline --format-version 1 > /dev/null
cargo run --locked --offline --no-default-features < "$work/expected.tsv"
cargo run --locked --offline --features async < "$work/expected.tsv"
