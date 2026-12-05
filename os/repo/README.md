# The apt repo

## ZeroPage OS

### GitHub Pages

ZeroPage Stable is live on the fork's Pages site. The primary archive
fingerprint is `41A0E6D9F0EF9159FF9D55C8558502271433FCF2`. The
[source descriptor](https://zzxzzk115.github.io/CardPuterZeroOS/apt/zeropage.sources),
[public key](https://zzxzzk115.github.io/CardPuterZeroOS/apt/zeropage-archive-keyring.pgp)
and [signed index](https://zzxzzk115.github.io/CardPuterZeroOS/apt/dists/stable/InRelease)
are served over HTTPS.

ZeroPage Stable 已上线，主密钥指纹为
`41A0E6D9F0EF9159FF9D55C8558502271433FCF2`。
通过 HTTPS 下载[源配置](https://zzxzzk115.github.io/CardPuterZeroOS/apt/zeropage.sources)、
[公钥](https://zzxzzk115.github.io/CardPuterZeroOS/apt/zeropage-archive-keyring.pgp)
和[已签名索引](https://zzxzzk115.github.io/CardPuterZeroOS/apt/dists/stable/InRelease)。

The fork has a manual **Publish ZeroPage Stable** workflow for the
`zeropage` branch. Enable GitHub Actions as the Pages source and allow
`zeropage` to deploy to the `github-pages` environment. Set the repository
variable `ZEROPAGE_APT_FINGERPRINT` to the primary archive key's full
fingerprint. Put the exported signing subkey in the Actions secret
`ZEROPAGE_APT_SIGNING_KEY`. For a protected subkey, use the separate
`ZEROPAGE_APT_SIGNING_PASSPHRASE` secret. The owner keeps the primary
key offline.

Select **First publish** for the first run. Subsequent runs authenticate
the live index and keep the previous package bytes. Run again before the
30-day index expiry. Pages serves the public packages, indexes, public
archive key and source descriptor under `/apt/`.

在 fork 的 **Settings → Pages** 选择 **GitHub Actions**，允许
`zeropage` 分支部署到 `github-pages`。将 ZeroPage 主密钥的
完整指纹存为变量 `ZEROPAGE_APT_FINGERPRINT`，签名子密钥存为
Actions 密钥 `ZEROPAGE_APT_SIGNING_KEY`。子密钥有密码时，密码
存为 `ZEROPAGE_APT_SIGNING_PASSPHRASE`。主密钥离线保存。

在 **Publish ZeroPage Stable** 手动发布，只有第一次勾选
**First publish**。以后每次会校验在线索引并保留上一版的原始包，
索引在 30 天内需要重新签名。Pages 上的安装包和公钥可公开下载。

### Local build

Build the packages, then stage an APT snapshot with the full fingerprint
of your own OpenPGP archive key. This build command runs offline against
the existing package directory. Supply the armored signing subkey through
`REPO_KEY` in the build environment. Supply
`REPO_SIGNING_PASSPHRASE` if the signing subkey is protected.

```sh
os/build.sh debs
os/build.sh zeropage-feed stable https://updates.example.org/apt "$fingerprint"
```

The snapshot under `os/out/zeropage-feed-*` contains the signed `apt/`
tree and a `setup/` directory. Serve `apt/` at the chosen HTTPS URI.
For a follow-up snapshot, set `ZEROPAGE_FEED_PREVIOUS` to the previous
`apt/` directory using its container path under `/out` or to the feed's
own HTTPS URI. The builder
checks its signatures, indexes and package hashes before keeping earlier
versions. The same command accepts `edge` for that suite.

To enable the source on a device, verify the exported public key
fingerprint against your archive key. Install
`setup/zeropage-archive-keyring.pgp` in `/etc/apt/keyrings/` and
`setup/zeropage.sources` in `/etc/apt/sources.list.d/`, both owned by
root and readable by APT. Settings then shows ZeroPage and Debian as the
configured sources. Open Updates to check the signed source. The Store
continues to use its own catalog.

## Upstream Gh0st OS

`publish.sh` builds the signed site GitHub Pages serves at
`https://therezor.github.io/CardPuterZeroOS/apt`, and `.github/workflows/apt.yml`
runs it. `docs/updates.md` has the design: suites, the pool, Valid-Until.

## The key, once

An Ed25519 primary key stays offline; only a signing subkey goes to CI.

```sh
export GNUPGHOME=$(mktemp -d)
gpg --quick-gen-key "Gh0st OS archive <15324879+therezor@users.noreply.github.com>" ed25519 cert never
fpr=$(gpg --list-keys --with-colons | awk -F: '$1 == "fpr" {print $10; exit}')
gpg --quick-add-key "$fpr" ed25519 sign 2y
# Keep this backup offline: the primary key makes new subkeys.
gpg --armor --export-secret-keys "$fpr" > gh0st-archive-primary.asc
# The public key goes in the image, from this folder.
gpg --export --export-options export-minimal "$fpr" > os/repo/gh0st-archive-keyring.pgp
# The subkey alone, for the APT_SIGNING_KEY secret.
gpg --armor --export-secret-subkeys "$fpr" | gh secret set APT_SIGNING_KEY
```

Then, in the repo's settings, Pages > Source: GitHub Actions. The
`github-pages` environment deploys from `dev` (edge) and `v*` tags (stable).

Commit `os/repo/gh0st-archive-keyring.pgp`. Images built before it
exists have no Gh0st OS source (`os/packages/gh0st-base/stage.sh`).

## By hand

```sh
os/build.sh fetch && os/build.sh debs
REPO_KEY="$(cat signing.asc)" os/build.sh publish edge   # os/out/pages/apt
REPO_PREV=https://therezor.github.io/CardPuterZeroOS/apt REPO_KEY=... os/build.sh publish edge
```

Without `REPO_PREV` the site starts empty. A subkey expires after two
years: make a new one with the primary key and replace the secret.
