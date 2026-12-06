#!/usr/bin/env python3
"""Build search evaluation cases from listening history.

Every distinct track that was played to the end becomes two cases:
  - history_title:        query = track title
  - history_title_artist: query = track title + main artist

A case passes when a track with that title by that artist ranks high enough.
The expected item is matched by title and artist rather than by id, because
the same recording often exists on several albums.

Usage:
  make_cases.py --user-db user.db --catalog-db catalog.db > history.jsonl
"""

import argparse
import json
import sqlite3
import sys


def open_readonly(path):
    return sqlite3.connect(f"file:{path}?mode=ro", uri=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--user-db", required=True)
    parser.add_argument("--catalog-db", required=True)
    args = parser.parse_args()

    users = open_readonly(args.user_db)
    plays = users.execute(
        """SELECT track_id, COUNT(*) FROM listening_events
           WHERE ended_at IS NOT NULL GROUP BY track_id"""
    ).fetchall()

    catalog = open_readonly(args.catalog_db)
    seen = set()
    written = 0
    for track_id, play_count in sorted(plays, key=lambda row: (-row[1], row[0])):
        row = catalog.execute(
            """SELECT t.name, a.name FROM tracks t
               JOIN track_artists ta ON ta.track_rowid = t.rowid
               JOIN artists a ON a.rowid = ta.artist_rowid
               WHERE t.id = ? ORDER BY ta.role, ta.rowid LIMIT 1""",
            (track_id,),
        ).fetchone()
        if row is None:
            continue
        title, artist = row
        key = (title.casefold(), artist.casefold())
        if len(title.strip()) < 2 or key in seen:
            continue
        seen.add(key)
        expect = {"title": title, "artist": artist}
        for group, query in (
            ("history_title", title),
            ("history_title_artist", f"{title} {artist}"),
        ):
            case = {
                "group": group,
                "query": query,
                "type": "track",
                "expect": expect,
                "weight": play_count,
            }
            sys.stdout.write(json.dumps(case, ensure_ascii=False) + "\n")
            written += 1
    print(f"wrote {written} cases from {len(plays)} played tracks", file=sys.stderr)


if __name__ == "__main__":
    main()
