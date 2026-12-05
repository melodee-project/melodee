# Dynamic playlist synthetic fixtures

These JSON documents exercise the native `melodee-dynamic-playlist/1` schema and
the two historical C# input vocabularies. Their shapes derive from public
configuration examples; they contain no private listener export, NAS metadata or
absolute path. Every identity is synthetic.

- `users-starred-songs*.json`, `users-rated-songs*.json` and `rated-songs*.json`
  are the same three configuration ids in original SQL, draft-wrapper and
  converted native forms.
- `top-played-synthetic.json` is an additional synthetic example, not a
  historical file.
- The `legacy-csharp` instance name is a fixture namespace. A real legacy import
  requires the operator to supply the source namespace and instance explicitly.
- Titles, descriptions, predicates, policy and state are asserted exactly by the
  interchange tests. Do not add private replay counts, account ids or artwork.
