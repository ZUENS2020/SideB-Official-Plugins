"""Offline maintainer operations. No signing key enters Git or CI."""
import os
from pathlib import Path
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey


def load(create=False):
    import win32crypt
    secret = Path(os.environ["LOCALAPPDATA"]) / "SideB-Signing/official.dpapi"
    if create and not secret.exists():
        secret.parent.mkdir(parents=True, exist_ok=True)
        key = Ed25519PrivateKey.generate()
        with secret.open("xb") as f:
            f.write(win32crypt.CryptProtectData(key.private_bytes_raw(), "Side B publisher", None, None, None, 1))
    key = Ed25519PrivateKey.from_private_bytes(win32crypt.CryptUnprotectData(secret.read_bytes(), None, None, None, 1)[1])
    pub = key.public_key().public_bytes_raw().hex()
    if create and not Path("release.pub").exists():
        Path("release.pub").write_text(pub+"\n", encoding="ascii")
    if pub != Path("release.pub").read_text().strip():
        raise ValueError("publisher key mismatch")
    return key


if __name__ == "__main__":
    load(True)
