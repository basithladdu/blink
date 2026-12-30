# Upload a screenshot and copy a link: finished, not switched on

Tested on a PC with pretend storage: `node test.mjs http://127.0.0.1:8799` while `npx wrangler dev --local --test-scheduled --port 8799 -c wrangler.jsonc` runs here (first load `0002_shots.sql` and `../migrations/0001_wishes.sql` with `wrangler d1 execute blink --local`).

What it does: 5 MB a picture, PNG or JPG, gone after 1, 7 or 30 days (the app asks for 7). 500 pictures a day and 8 GB in all, so it stays under the 10 GB that Cloudflare R2 gives free. The link cannot be guessed and search engines are told to stay out. The person who uploaded it can delete it. One report hides it for everyone. If the picture has a checked date, the page shows it.

To switch it on, after Basith's yes:
1. Create the R2 bucket `blink-shots`. Cloudflare may ask for a payment card for R2.
2. Move `0002_shots.sql` to `../migrations/` and run it on the live database.
3. Copy these lines from `wrangler.jsonc` here to the live one: `r2_buckets`, `triggers`, and `/s/*` in `run_worker_first`. Keep its `routes`.
4. Change the privacy page: what is uploaded, for how long, who can see it, how to delete and report it. The home page and the check page say that pictures are not uploaded: say "unless you press Upload".
5. Set `LINK_READY` to true in `src/win/more.rs`, build, and try one real upload from the app. The app and the website have not talked to each other yet.
6. Look at reported pictures: `SELECT * FROM shots WHERE hidden = 1`. Decide who does this, and how fast. It is needed from the first day.
