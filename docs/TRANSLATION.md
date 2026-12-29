# Automatic catalog description translation

In the application details page, Kelowa can translate the public description
of Flathub, AppImage Vault, PkgForge AnyLinux and GitHub catalog entries into
the currently selected interface language:

- **Português (Brasil)** → `Autodetect|pt-BR`
- **Español** → `Autodetect|es`
- **English** → no translation is offered, because catalog copy is already
  expected in English.

The behavior is controlled by **Translate descriptions automatically** in
Settings, enabled by default for Spanish and Brazilian Portuguese. A manual
button is also available. Descriptions longer than 4000 UTF-8 bytes are
translated partially and marked as such.

## Provider and data sent

Translation uses the free [MyMemory](https://mymemory.translated.net/) HTTP
API. Only the public summary/description shown on the details page is sent.
Search queries, account data, local paths, configured tokens and entire
catalog feeds are not sent. Automatic GitHub translation is skipped while a
GitHub token is configured; the manual button still lets the user choose to
send the public repository description.

The original application name is masked with neutral placeholders before the
request and restored with the exact casing found in the catalog, so machine
translation cannot rename apps. If the provider loses a placeholder, the
translation fails instead of showing a corrupted name or token.

MyMemory's free tier has usage quotas and returns machine translations whose
accuracy is not guaranteed by Kelowa. Quota and network errors show a
localized notification and are not cached.

## Privacy and cache

Results are cached locally, keyed by the protected source text and target
language, under:

```text
$XDG_CACHE_HOME/kelowa-store/translations/mymemory-auto-<target>
```

Failed, empty and quota responses are never cached. The provider is contacted
lazily when details are opened (or when the manual button is clicked), not
during catalog refresh. Users who do not want third-party translation requests
should disable automatic translation in Settings and avoid the manual button.
