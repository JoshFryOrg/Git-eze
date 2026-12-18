#!/usr/bin/env bash
# Builds the made-up repository the README's pictures show: `bash ci/readme/demo-repo.sh <dir>`.
# Invented people at example.com (only ever Alice Smith and Bob Johnson, maintainer 2026-12-18), fixed dates, a remote (a bare clone beside it), branches, a merge, a tag, a stash
# and uncommitted changes, so every part of the main window has something to show. Rebuilt from nothing each run.
set -euo pipefail
dir=${1:?usage: demo-repo.sh <dir>}
rm -rf "$dir"
mkdir -p "$dir"
repo="$dir/weather-station"
git init -q -b main "$repo"
cd "$repo"
git config user.name "Alice Smith"
git config user.email alice@example.com
git config commit.gpgsign false
git config core.autocrlf false

day=0
commit() { # commit <author> <email> <message>
  day=$((day + 1))
  local when="2026-11-$(printf %02d "$day")T10:00:00+00:00"
  GIT_AUTHOR_NAME="$1" GIT_AUTHOR_EMAIL="$2" GIT_AUTHOR_DATE="$when" GIT_COMMITTER_DATE="$when" \
    git commit -q -m "$3"
}
write() { mkdir -p "$(dirname "$1")"; printf '%s\n' "$2" >"$1"; git add -- "$1"; }

write README.md "# Weather station
Reads the sensors on the roof and keeps a week of readings."
write src/main.rs 'fn main() {
    let reading = sensors::read();
    println!("{reading}");
}'
commit "Alice Smith" alice@example.com "Start the weather station"
write src/sensors.rs 'pub fn read() -> f32 {
    21.5
}'
commit "Alice Smith" alice@example.com "Read the temperature sensor"
write src/store.rs 'pub struct Store {
    readings: Vec<f32>,
}'
commit "Alice Smith" alice@example.com "Keep a week of readings"
git tag -a v0.1.0 -m "First release"

git switch -q -c feature/forecast
write src/forecast.rs 'pub fn tomorrow(readings: &[f32]) -> f32 {
    readings.iter().sum::<f32>() / readings.len() as f32
}'
commit "Bob Johnson" bob@example.com "Forecast tomorrow from the last week"
write src/forecast.rs 'pub fn tomorrow(readings: &[f32]) -> Option<f32> {
    if readings.is_empty() {
        return None;
    }
    Some(readings.iter().sum::<f32>() / readings.len() as f32)
}'
commit "Bob Johnson" bob@example.com "No forecast without readings"

git switch -q main
write src/sensors.rs 'pub fn read() -> f32 {
    // Degrees Celsius, to one decimal place.
    (21.54_f32 * 10.0).round() / 10.0
}'
commit "Alice Smith" alice@example.com "Round readings to one decimal place"
day=$((day + 1))
when="2026-11-$(printf %02d "$day")T10:00:00+00:00"; GIT_AUTHOR_DATE="$when" GIT_COMMITTER_DATE="$when" \
  git merge -q --no-ff feature/forecast -m "Merge the forecast"
write docs/units.md "Temperatures are in degrees Celsius."
commit "Alice Smith" alice@example.com "Say which units readings use"
git tag -a v0.2.0 -m "Forecasts"

git switch -q -c fix/humidity
write src/sensors.rs 'pub fn read() -> f32 {
    // Degrees Celsius, to one decimal place.
    (21.54_f32 * 10.0).round() / 10.0
}

pub fn humidity() -> f32 {
    48.0
}'
commit "Bob Johnson" bob@example.com "Read the humidity sensor"
git switch -q main

# The remote: a bare clone, so branches show both sides and one is ahead.
git clone -q --bare . "$dir/origin.git"
git remote add origin "$dir/origin.git"
git fetch -q origin
git branch -q -u origin/main main
write src/alerts.rs 'pub fn frost(reading: f32) -> bool {
    reading < 0.0
}'
commit "Alice Smith" alice@example.com "Warn when frost is likely"

# Work in progress: a stash, and changes not yet committed.
printf '%s\n' "Wind speed is next." >>README.md
GIT_AUTHOR_DATE="2026-11-20T10:00:00+00:00" GIT_COMMITTER_DATE="2026-11-20T10:00:00+00:00" \
  git stash push -q -m "Notes on wind speed"
write src/store.rs 'pub struct Store {
    readings: Vec<f32>,
    humidity: Vec<f32>,
}'
git reset -q
printf '%s\n' '- Rain gauge' >>docs/units.md
echo "built $repo"
