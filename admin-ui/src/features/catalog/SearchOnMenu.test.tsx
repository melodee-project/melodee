import { describe, expect, it, beforeEach } from "vitest";
import {
  DEFAULT_SEARCH_ENGINES,
  buildSearchUrl,
  isValidSearchTemplate,
  loadSearchEngines,
  saveSearchEngines,
} from "./SearchOnMenu";

describe("SearchOnMenu helpers", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  it("provides Google, DuckDuckGo, Brave and Bing as defaults", () => {
    const defaults = loadSearchEngines();
    expect(defaults.map((e) => e.name)).toEqual([
      "Google",
      "DuckDuckGo",
      "Brave",
      "Bing",
    ]);
    expect(DEFAULT_SEARCH_ENGINES).toHaveLength(4);
  });

  it("URL-encodes search queries in templates", () => {
    expect(
      buildSearchUrl(
        "https://www.google.com/search?q={query}",
        "Heart & Soul / Dreamboat Annie",
      ),
    ).toBe(
      "https://www.google.com/search?q=Heart%20%26%20Soul%20%2F%20Dreamboat%20Annie",
    );
  });

  it("validates http/https templates with {query} and rejects unsafe schemes", () => {
    expect(isValidSearchTemplate("https://www.discogs.com/search/?q={query}")).toBe(
      true,
    );
    expect(isValidSearchTemplate("https://example.com/no-placeholder")).toBe(false);
    expect(isValidSearchTemplate("javascript:alert('{query}')")).toBe(false);
  });

  it("persists and reloads custom search engines", () => {
    saveSearchEngines([
      ...DEFAULT_SEARCH_ENGINES,
      {
        id: "discogs",
        name: "Discogs",
        urlTemplate: "https://www.discogs.com/search/?q={query}",
      },
    ]);
    expect(loadSearchEngines().map((e) => e.name)).toEqual([
      "Google",
      "DuckDuckGo",
      "Brave",
      "Bing",
      "Discogs",
    ]);
  });
});
