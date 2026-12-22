#!/bin/bash
# Creates a local self-signed code-signing certificate in the macOS login keychain, once.
# It is safe to run again: when the certificate and key are already there, it does nothing.
# macOS permissions are still requested by the app itself on first launch.

set -euo pipefail

if [ "$(uname -s)" != "Darwin" ]; then
  echo "This setup is only for macOS." >&2
  exit 1
fi

CERT_NAME="Tapo Controller Local Signing"
KEYCHAIN="${TAPO_SIGNING_KEYCHAIN:-$HOME/Library/Keychains/login.keychain-db}"

if [ ! -f "$KEYCHAIN" ]; then
  echo "Keychain not found: $KEYCHAIN" >&2
  exit 1
fi

if security find-identity -p codesigning "$KEYCHAIN" 2>/dev/null | grep -F "\"$CERT_NAME\"" >/dev/null 2>&1; then
  echo "The local signing certificate \"$CERT_NAME\" is already in $KEYCHAIN."
  exit 0
fi

if security find-certificate -c "$CERT_NAME" "$KEYCHAIN" >/dev/null 2>&1; then
  # A certificate without its private key cannot sign; replace that incomplete leftover.
  security delete-certificate -c "$CERT_NAME" "$KEYCHAIN" >/dev/null 2>&1 || true
fi

tmp_dir="$(mktemp -d "${TMPDIR:-/tmp}/tapo-signing.XXXXXX")"
trap 'rm -rf "$tmp_dir"' EXIT

cat > "$tmp_dir/cert.cnf" <<'EOF'
[req]
distinguished_name=dn
x509_extensions=ext
prompt=no
[dn]
CN=Tapo Controller Local Signing
O=Tapo Controller
[ext]
basicConstraints=critical,CA:FALSE
keyUsage=critical,digitalSignature
extendedKeyUsage=critical,codeSigning
subjectKeyIdentifier=hash
EOF

/usr/bin/openssl req -x509 -newkey rsa:2048 -nodes \
  -keyout "$tmp_dir/key.pem" -out "$tmp_dir/cert.pem" \
  -days 3650 -config "$tmp_dir/cert.cnf" -sha256 >/dev/null 2>&1
/usr/bin/openssl rsa -in "$tmp_dir/key.pem" -out "$tmp_dir/key_rsa.pem" >/dev/null 2>&1

security import "$tmp_dir/cert.pem" -k "$KEYCHAIN" -t cert -f pemseq >/dev/null
security import "$tmp_dir/key_rsa.pem" -k "$KEYCHAIN" -t priv -f pemseq -P "" \
  -T /usr/bin/codesign -T /usr/bin/security >/dev/null

if ! security find-identity -p codesigning "$KEYCHAIN" 2>/dev/null | grep -F "\"$CERT_NAME\"" >/dev/null 2>&1; then
  echo "The signing certificate was imported, but codesign cannot see the identity in $KEYCHAIN." >&2
  echo "Unlock the login keychain and run 'npm run setup:mac-signing' again." >&2
  exit 1
fi

echo "Created the local signing certificate \"$CERT_NAME\" in $KEYCHAIN."
echo "The app will request macOS permissions itself on first launch."
