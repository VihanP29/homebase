# Homebase Capture for Chrome

Load this directory as an unpacked Manifest V3 extension in Chrome's
Extensions page when testing Chrome integration. An installed macOS Homebase app
built with the capture URL scheme handles the handoff.

1. Open a synthetic HTTP or HTTPS page and click **Capture in Homebase** in Chrome.
2. Check the title and URL in the popup, then choose **Review in Homebase**.
3. Check the same content in Homebase and choose **Save to Inbox** or **Discard**.
   Choose **Private capture** before saving if the record should be private.

An explicit browser toolbar click grants access to the active tab. The popup
reads that tab's title and URL. It does not read page contents, monitor other
tabs, listen in the background, store data, or make network requests. The
browser can show its external-application prompt on first use. Canceling that
prompt leaves the page untouched. If Homebase is unavailable, open the installed
app and invoke the extension again.

Test the local payload logic with `node --test extensions/chrome/check-handoff.mjs`.
