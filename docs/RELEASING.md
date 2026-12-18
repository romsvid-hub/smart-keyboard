# Releasing

How to publish a new version. Nothing here runs on its own: every step is started by hand.

## 1. Prepare

1. Set the same version in three files: `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`.
2. Move the "unreleased" notes in `CHANGELOG.md` under the new version and date.
3. Run all checks from [TESTING.md](TESTING.md), and try the app by hand on macOS and Windows.
4. Commit: `chore: release vX.Y.Z`.

## 2. Build on GitHub

Push a tag with the version:

```bash
git tag v0.1.0
git push origin v0.1.0
```

The `Release` workflow (`.github/workflows/release.yml`) builds:

- macOS: one universal `.dmg` for Apple Silicon and Intel;
- Windows: `.msi` and `-setup.exe`.

It attaches them to a **draft** release. You can also start it by hand from the Actions tab.

If the workflow fails with "Resource not accessible by integration", open the repository Settings, then Actions, then General, and set Workflow permissions to "Read and write permissions".

## 3. Publish

1. Open the draft on the Releases page.
2. Download each installer and check that it opens.
3. Paste the changelog notes into the description.
4. Publish.

## Not signed yet

The builds are not signed or notarized. The README explains how users open them. Signing (Apple Developer ID and a Windows code-signing certificate) is planned after v1.
