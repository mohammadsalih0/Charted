#!/bin/bash
# Creates the release keystore (once), keeps it in ~/.config/charted-signing and stores it as GitHub secrets.
#   scripts/signing-setup.sh [OWNER/REPO]
# Needs keytool (a JDK) and gh, signed in with 'gh auth login'. Running it again re-uploads the same key.
set -euo pipefail
REPO=${1:-mohammadsalih0/Charted}
DIR=${XDG_CONFIG_HOME:-$HOME/.config}/charted-signing
KS=$DIR/release.keystore
ENVF=$DIR/signing.env
for t in keytool gh base64 openssl; do command -v $t >/dev/null || { echo "missing: $t" >&2; exit 1; }; done
gh repo view "$REPO" >/dev/null || { echo "cannot reach $REPO (create it, then 'gh auth login')" >&2; exit 1; }
umask 077
mkdir -p "$DIR"
if [ ! -f "$KS" ]; then
    KEY_STORE_PASSWORD=$(openssl rand -hex 24)
    export KEY_STORE_PASSWORD
    printf 'ALIAS=charted\nKEY_STORE_PASSWORD=%s\n' "$KEY_STORE_PASSWORD" >"$ENVF"
    keytool -genkeypair -keystore "$KS" -storetype PKCS12 -alias charted -keyalg RSA -keysize 4096 \
        -validity 10000 -dname "CN=Charted" -storepass:env KEY_STORE_PASSWORD -keypass:env KEY_STORE_PASSWORD
fi
[ -f "$ENVF" ] || { echo "$KS exists but $ENVF is missing; not replacing your key" >&2; exit 1; }
. "$ENVF"
base64 -w0 "$KS" | gh secret set SIGNING_KEY -R "$REPO"
printf %s "$KEY_STORE_PASSWORD" | gh secret set KEY_STORE_PASSWORD -R "$REPO"
printf %s "$KEY_STORE_PASSWORD" | gh secret set KEY_PASSWORD -R "$REPO"
printf %s "$ALIAS" | gh secret set ALIAS -R "$REPO"
echo "Secrets set on $REPO."
echo "BACK UP $DIR somewhere safe: without it, installed copies can never be updated."
