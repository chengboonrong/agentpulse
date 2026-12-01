# AgentPulse landing page SEO

Production baseline checked on 2026-12-01.

## How Google Search works

Google discovers URLs through links and sitemaps, fetches pages it can crawl, and may add their content to its index. At search time, it selects relevant indexed pages for the query. A public HTTP 200 response and indexable content make a page eligible. Indexing and ranking depend on Google's systems. [How Google Search works](https://developers.google.com/search/docs/fundamentals/how-search-works) · [Technical requirements](https://developers.google.com/search/docs/essentials/technical)

Google can build a result title from the HTML title, the visible heading, Open Graph metadata, and links from other pages. It usually builds the snippet from page content and can use the meta description when it better describes the page for that query. [Title links](https://developers.google.com/search/docs/appearance/title-link) · [Snippets](https://developers.google.com/search/docs/appearance/snippet)

## Baseline and changes

- The [homepage](https://agentpulse.snitco.com/) and [privacy page](https://agentpulse.snitco.com/privacy.html) returned HTTP 200. The [GitHub Pages alias](https://chengboonrong.github.io/agentpulse/) returned HTTP 301 to the custom domain. The homepage serves its content in HTML and declares the custom domain as canonical. Keep those signals aligned. [Canonical URLs](https://developers.google.com/search/docs/crawling-indexing/consolidate-duplicate-urls)
- The original title and heading said “Watch your agents work.” The HTML title, visible heading and Open Graph title now describe AgentPulse as a macOS AI coding agent monitor. The description and introduction explain live session activity, token usage and costs. The compatibility list includes Qwen Code, which ships in v0.0.11. [Title links](https://developers.google.com/search/docs/appearance/title-link) · [SEO Starter Guide](https://developers.google.com/search/docs/fundamentals/seo-starter-guide) · [AgentPulse roadmap](roadmap.md)
- The project README links to the canonical homepage so GitHub visitors and crawlers can find it. The two site pages already link to one another. Both `/robots.txt` and `/sitemap.xml` returned HTTP 404. A missing robots file imposes no crawl restrictions, and a sitemap is optional for a small, well-linked site. [Crawlable links](https://developers.google.com/search/docs/crawling-indexing/links-crawlable) · [Robots.txt handling](https://developers.google.com/crawling/docs/robots-txt/robots-txt-spec) · [Sitemaps overview](https://developers.google.com/search/docs/crawling-indexing/sitemaps/overview)
- Google requires a genuine review or rating on the page for the software-app rich result. The Mac page has neither, so defer that markup. [Software app structured data](https://developers.google.com/search/docs/appearance/structured-data/software-app)

## Verification

1. Run `python3 scripts/check-site.py` and check that the HTML exposes the updated title, description, heading, compatibility, and canonical URL.
2. After deployment, fetch the canonical URL and confirm HTTP 200 and the updated HTML. Use URL Inspection in the verified Search Console property to test the live URL and check the indexed URL and Google's selected canonical. [URL Inspection](https://support.google.com/webmasters/answer/9012289)
3. Compare homepage impressions, clicks and click-through rate across comparable periods after recrawling. Treat “AI coding agent monitor for macOS” as descriptive copy. Search Console queries can show which wording people actually use. [Search Console Performance report](https://support.google.com/webmasters/answer/7576553)
