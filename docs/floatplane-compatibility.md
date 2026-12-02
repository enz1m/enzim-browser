# Floatplane compatibility

Floatplane sign-in requires Cloudflare Turnstile. In the
`343bc9b972-pgo-v3` WPE runtime, the challenge can remain at **Verifying**
even when cookies and JavaScript are available. See WPE issue #46.

Cloudflare documents limited support for embedded browsers in its
[supported browsers guide](https://developers.cloudflare.com/cloudflare-challenges/reference/supported-browsers/)
and [WebView configuration guide](https://developers.cloudflare.com/turnstile/get-started/mobile-implementation/).
