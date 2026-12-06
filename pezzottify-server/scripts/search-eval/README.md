# Search evaluation

Measures where the expected item ranks for a set of queries, so search changes
can be compared against a baseline instead of judged by feel.

- `curated.jsonl`: hand-written cases. Well-known tracks, albums and artists
  (`famous`), plus `browse` cases that compare how many items of a type the
  search returns with how many contain every query word.
- `make_cases.py`: builds cases from listening history. Every played track
  becomes a title query and a title + main artist query.
- `src/bin/search_eval.rs`: runs the cases. It opens the search database
  read-only, so it can run against a live server's files.

```bash
cargo build --release --bin search_eval
python3 scripts/search-eval/make_cases.py \
  --user-db "$DB/user.db" --catalog-db "$DB/catalog.db" > history.jsonl
target/release/search_eval --search-db "$DB/search.db" --catalog-db "$DB/catalog.db" \
  --cases scripts/search-eval/curated.jsonl --cases history.jsonl \
  --details results.jsonl
```

An expected item matches by title and artist, not by id, because the same
recording often exists on several albums. Titles match with suffixes such as
" - Remastered 2014" or " (Live)" removed. Ranks are counted among results of
the expected type, out of the 80 results production streaming search requests.
