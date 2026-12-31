# DownloadForge Browser Extension Packaging Guide

This guide documents the procedures for packaging and submitting the DownloadForge browser extension to the official browser web stores.

## Single Source of Truth for Extension IDs
Extension IDs and host authorizations are configured in:
`extension/allowed-ids.json`

- **Chromium (Chrome / Edge / Brave):**
  - Developer / Unpacked: `knldjmfmopnpolahpmmgbagdohdnhkik`
  - Web Store production: `enfndmailbgoackchcchkpnemhakhoci`
  - Fixed unpacked ID: `dbnjkkbpijeedjeobakkomeninodanfi`. It comes from the `"key"` in `manifest.json`: `node build.mjs` keeps the key in `dist/chrome` ("Load unpacked"; the Windows installer ships it) and drops it from `dist/chrome-store`, the source of the store zips. Only the public key is in the repo; packing a signed `.crx` with this ID would need the private key, which was not kept.
- **Firefox:**
  - Gecko ID: `downloadforge@native.local`
  - Legacy/Compat ID: `awesome-downloader@morluto.local`

Any changes to allowed extension IDs must be updated in `extension/allowed-ids.json`. Automated regression tests in `extension/manifests.test.cjs` verify that bridge manifests and installer scripts remain synchronized with this file.

---

## Building Local Packages

Run the packaging script from the extension directory. On Windows, ensure
Python 3.11 or newer is available as `python` for ZIP creation. Linux and
macOS use the system `zip` command. Use `node build.mjs --no-zip` to build
only the unpacked extension folders.

```bash
cd extension
node build.mjs
```

This generates:
1. `extension/dist/chrome/`: Unpacked Chromium extension.
   `extension/dist/chrome-store/`: the same without the `"key"` (store zips are built from it).
2. `extension/dist/firefox/`: Unpacked Firefox extension.
3. `extension/dist/downloadforge-chrome.zip`: Package ready for Chrome Web Store.
4. `extension/dist/downloadforge-edge.zip`: Package ready for Microsoft Edge Add-ons.
5. `extension/dist/downloadforge-firefox.zip`: Unsigned source package for Mozilla Add-on Developer Hub (AMO).

---

## Store Submission Procedures (Manual Review)

### 1. Chrome Web Store
1. Log in to the [Chrome Developer Dashboard](https://chrome.google.com/webstore/devconsole).
2. Click **New Item** or select **DownloadForge Integration**.
3. Upload `extension/dist/downloadforge-chrome.zip`.
4. Fill in store listing metadata, icons, and screenshots.
5. Submit for review.

### 2. Microsoft Edge Add-ons
1. Log in to the [Microsoft Partner Center](https://partner.microsoft.com/dashboard/microsoftedge).
2. Select your extension or create a new extension submission.
3. Upload `extension/dist/downloadforge-edge.zip`.
4. Review permissions and complete the privacy and listing details.
5. Submit for certification.

### 3. Mozilla Add-ons (Firefox AMO)
1. Log in to the [Mozilla Add-on Developer Hub](https://addons.mozilla.org/developers/).
2. Click **Submit a New Add-on**.
3. Select "On your own" (self-distribution) or "On this site" (listed on AMO).
4. Upload `extension/dist/downloadforge-firefox.zip`.
5. Once signed by Mozilla's automated review pipeline, download the signed `.xpi` file for distribution.
