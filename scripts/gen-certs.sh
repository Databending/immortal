#!/usr/bin/env bash
#
# Generates the worker-plane certificate set: one self-signed CA, one server keypair, one
# client keypair shared by every worker.
#
#   ./scripts/gen-certs.sh [output-dir]      # default: ./certs
#
# Point IMMORTAL_TLS_DIR at the output directory on both the server and the workers. The
# server reads ca.crt/server.crt/server.key; a worker reads ca.crt/client.crt/client.key.
#
# Both ends of this connection are ours, so there is no public CA, no ACME, and no issuing
# service: the CA is a key pair in a file, and trust is "signed by that key". Every worker
# shares one client certificate on purpose -- the certificate proves fleet membership and
# carries no identity, because a per-pool certificate cannot distinguish one worker from
# another anyway. Anything needing per-run authority needs a per-run credential instead.
#
# Rotation is to re-run this script and restart. With the default lifetimes that is a yearly
# chore, not a subsystem. ca.key is the only long-lived secret here; it never leaves the
# machine that issues certificates, and nothing at runtime needs it.
set -euo pipefail

OUT_DIR="${1:-./certs}"
DOMAIN="${IMMORTAL_TLS_DOMAIN:-immortal}"
CA_DAYS="${CA_DAYS:-3650}"
LEAF_DAYS="${LEAF_DAYS:-825}"
# Extra server SANs, openssl syntax, comma-separated. e.g. EXTRA_SANS="DNS:immortal.internal"
EXTRA_SANS="${EXTRA_SANS:-}"

command -v openssl >/dev/null || { echo "openssl not found on PATH" >&2; exit 1; }

mkdir -p "$OUT_DIR"
cd "$OUT_DIR"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

SERVER_SANS="DNS:${DOMAIN},DNS:localhost,IP:127.0.0.1"
[ -n "$EXTRA_SANS" ] && SERVER_SANS="${SERVER_SANS},${EXTRA_SANS}"

# EC keys are generated with `ecparam` rather than `req -newkey ec -pkeyopt ...` because the
# latter is not accepted by every openssl/libressl build that ships as `openssl`.
new_key() { openssl ecparam -name prime256v1 -genkey -noout -out "$1" 2>/dev/null; }

# ---- CA -------------------------------------------------------------------------------------
if [ -f ca.key ] && [ -f ca.crt ]; then
    echo "reusing existing CA (ca.key, ca.crt)"
else
    echo "generating CA, valid ${CA_DAYS} days"
    new_key ca.key
    cat > "$TMP/ca.ext" <<EXT
basicConstraints = critical,CA:TRUE,pathlen:0
keyUsage = critical,keyCertSign,cRLSign
subjectKeyIdentifier = hash
EXT
    openssl req -x509 -new -key ca.key -sha256 -days "$CA_DAYS" \
        -subj "/CN=immortal-worker-plane-ca" \
        -extensions v3_ca -config <(cat <<CFG
[req]
distinguished_name = dn
prompt = no
[dn]
CN = immortal-worker-plane-ca
[v3_ca]
basicConstraints = critical,CA:TRUE,pathlen:0
keyUsage = critical,keyCertSign,cRLSign
subjectKeyIdentifier = hash
CFG
) -out ca.crt
fi

# ---- leaf helper ----------------------------------------------------------------------------
# $1 basename, $2 CN, $3 extendedKeyUsage, $4 subjectAltName (may be empty)
issue_leaf() {
    local base="$1" cn="$2" eku="$3" sans="$4"
    echo "generating ${base} certificate, valid ${LEAF_DAYS} days"
    new_key "${base}.key"
    openssl req -new -key "${base}.key" -subj "/CN=${cn}" -out "$TMP/${base}.csr"
    {
        echo "basicConstraints = critical,CA:FALSE"
        echo "keyUsage = critical,digitalSignature,keyEncipherment"
        echo "extendedKeyUsage = ${eku}"
        echo "subjectKeyIdentifier = hash"
        echo "authorityKeyIdentifier = keyid,issuer"
        [ -n "$sans" ] && echo "subjectAltName = ${sans}"
    } > "$TMP/${base}.ext"
    openssl x509 -req -in "$TMP/${base}.csr" \
        -CA ca.crt -CAkey ca.key -CAcreateserial \
        -days "$LEAF_DAYS" -sha256 \
        -extfile "$TMP/${base}.ext" \
        -out "${base}.crt" 2>/dev/null
}

# The server certificate needs serverAuth and a SAN matching IMMORTAL_TLS_DOMAIN, which is what
# the client verifies against. A certificate with no matching SAN fails the handshake even
# though it chains to the right CA.
issue_leaf server "$DOMAIN" serverAuth "$SERVER_SANS"

# The client certificate needs clientAuth and no SAN: nothing verifies a worker's name, only
# that its certificate chains to our CA.
issue_leaf client immortal-worker clientAuth ""

chmod 600 ca.key server.key client.key
chmod 644 ca.crt server.crt client.crt

echo
echo "wrote to $(pwd):"
ls -l ca.crt ca.key server.crt server.key client.crt client.key | awk '{print "  " $1 "  " $NF}'
echo
echo "server SANs: ${SERVER_SANS}"
echo "next: export IMMORTAL_TLS_DIR=$(pwd)"
echo "      the Immortal URL must then use https:// (e.g. https://${DOMAIN}:10000)"
