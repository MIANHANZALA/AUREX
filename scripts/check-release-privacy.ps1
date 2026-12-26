param(
    [string]$TargetDir = '',
    [string]$DistDir = '',
    [string]$InstallerPayloadDir = ''
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
if (-not $TargetDir) { $TargetDir = Join-Path $repoRoot 'target' }
if (-not $DistDir) { $DistDir = Join-Path $repoRoot 'dist' }

$pyScript = @'
import os, sys, tempfile, zipfile, shutil

target_dir = sys.argv[1] if len(sys.argv) > 1 else ""
dist_dir = sys.argv[2] if len(sys.argv) > 2 else ""
payload_dir = sys.argv[3] if len(sys.argv) > 3 else ""
username = os.environ.get("USERNAME", "")
userprofile = os.environ.get("USERPROFILE", "")

raw_patterns = [
    r"hdmovie4",
    r"King%20",
    r"workers.dev",
    r"magnific",
    r"freepik",
    r"discordapp",
    r"BEGIN PRIVATE KEY",
    r"BEGIN RSA PRIVATE KEY",
    r"BEGIN OPENSSH PRIVATE KEY",
    r"ghp_",
    r"C:\\Users\\",
    r"C:/Users/",
]
if username and len(username) >= 3 and username.lower() not in ("runner", "runneradmin", "user", "admin", "administrator", "default"):
    raw_patterns.append(username)
if userprofile and len(userprofile) >= 6:
    raw_patterns.append(userprofile)
    raw_patterns.append(userprofile.replace("\\", "/"))

encoded_patterns = []
for p in dict.fromkeys(raw_patterns):
    encoded_patterns.append((p, "ascii", p.encode("utf-8").lower()))
    encoded_patterns.append((p, "utf-16le", p.encode("utf-16le").lower()))

def scan_file(label, path):
    data = open(path, "rb").read()
    low = data.lower()
    # Allow the official public GitHub repository slug without weakening personal username detection elsewhere.
    if label.lower().endswith((".md", ".txt", ".json", ".yml", ".yaml", ".iss")):
        low = low.replace(b"mianhanzala/aurex", b"public-repo/aurex")
    hits = []
    for pat, enc, needle in encoded_patterns:
        idx = low.find(needle)
        if idx != -1:
            start = max(0, idx - 24)
            end = min(len(data), idx + len(needle) + 40)
            snippet = data[start:end].decode("ascii" if enc == "ascii" else "utf-16le", errors="replace").replace("\r", " ").replace("\n", " ")
            hits.append((label, pat, enc, snippet[:90]))
    return hits

all_hits = []
scanned = []

def scan_path(label, path):
    if os.path.isfile(path):
        scanned.append(label)
        all_hits.extend(scan_file(label, path))

def scan_dir(label, directory):
    if not os.path.isdir(directory):
        return
    for root, _, files in os.walk(directory):
        for fn in sorted(files):
            fp = os.path.join(root, fn)
            rel = os.path.relpath(fp, directory)
            scan_path(f"{label}:{rel}", fp)

def scan_zip(label, zpath):
    if not os.path.isfile(zpath):
        return
    tmp = tempfile.mkdtemp(prefix="aurex-privscan-")
    try:
        with zipfile.ZipFile(zpath) as z:
            z.extractall(tmp)
        scan_dir(label, tmp)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

release_dir = os.path.join(target_dir, "release")
scan_path("aurex.exe", os.path.join(release_dir, "aurex.exe"))
scan_path("aurex-native-host.exe", os.path.join(release_dir, "aurex-native-host.exe"))

# Scan all distributed PDBs, ZIPs, and EXEs in dist/ dynamically so versioned names are always covered.
if os.path.isdir(dist_dir):
    for root, _, files in os.walk(dist_dir):
        for fn in sorted(files):
            fp = os.path.join(root, fn)
            low_fn = fn.lower()
            if low_fn.endswith(".pdb"):
                scan_path(f"dist-pdb:{fn}", fp)
            elif low_fn.endswith(".zip"):
                scan_zip(fn, fp)
            elif low_fn.endswith(".exe"):
                scan_path(fn, fp)
if payload_dir:
    scan_dir("installer-payload", payload_dir)

print(f"PRIVACY_SCAN_FILES={len(scanned)}")
if all_hits:
    print(f"PRIVACY_SCAN_FAIL HITS={len(all_hits)}")
    for label, pat, enc, snippet in all_hits[:30]:
        print(f"  [{enc}] {label} matched '{pat}': {snippet}")
    sys.exit(1)
print("PRIVACY_SCAN_PASS=0_HITS")
'@

$pyScript | python - $TargetDir $DistDir $InstallerPayloadDir
if ($LASTEXITCODE -ne 0) {
    throw "Release privacy scan failed — packaging aborted."
}
