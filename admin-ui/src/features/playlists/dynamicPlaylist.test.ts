import { describe, expect, it } from "vitest";
import {
  MAX_IMPORT_BYTES,
  PLAYLIST_TEMPLATES,
  applyTemplate,
  byteOffsetToCodeUnitIndex,
  catalogUpdateBody,
  copyDraftFromDefinition,
  copyTitle,
  createBody,
  defaultDraft,
  definitionFilename,
  describeDraftDifferences,
  detectSnapshot,
  diagnosticPosition,
  displayBasename,
  draftFromDefinition,
  durationCoverageLabel,
  parseImportText,
  personalUpdateBody,
  policyLabel,
  previewBody,
  sanitizeFilenameStem,
  snapshotFilename,
  utf8ByteLength,
  validateDraftLocal,
} from "./dynamicPlaylist";
import { definition, evaluationPage } from "./testSupport";

describe("playlist defaults and templates", () => {
  it("defaults a new definition to private, inactive, random and 100", () => {
    const draft = defaultDraft();
    expect(draft.visibility).toBe("private");
    expect(draft.isActive).toBe(false);
    expect(draft.resultPolicy).toEqual({ order: "random", maxTracks: 100 });
    expect(draft.mqlQuery).toBe("");
  });

  it("copies a definition as a private inactive copy without identity or artwork", () => {
    const source = definition({
      title: "Rated Tracks",
      visibility: "public",
      isActive: true,
    });
    const draft = copyDraftFromDefinition(source);
    expect(draft.title).toBe("Copy of Rated Tracks");
    expect(draft.visibility).toBe("private");
    expect(draft.isActive).toBe(false);
    expect(draft.mqlQuery).toBe(source.mqlQuery);
    expect(draft.resultPolicy).toEqual(source.resultPolicy);
    expect(JSON.stringify(draft)).not.toContain(source.id);
  });

  it("inserts the exact section 2.1 predicates and policies", () => {
    const byKey = Object.fromEntries(
      PLAYLIST_TEMPLATES.map((item) => [item.key, item]),
    );
    expect(byKey.favorites?.mql).toBe("preference.favorite = true");
    expect(byKey.rated?.mql).toBe("preference.rating > 0");
    expect(byKey.community?.mql).toBe("community.has_rating = true");
    expect(byKey.top_played?.mql).toBe("history.play_count > 0");
    expect(byKey.top_played?.policy).toEqual({
      order: "play_count_desc",
      maxTracks: 100,
    });
    expect(byKey.top_played?.visibility).toBe("private");
    expect(byKey.top_played?.isActive).toBe(false);
    const applied = applyTemplate(defaultDraft(), byKey.community!);
    expect(applied.mqlQuery).toBe("community.has_rating = true");
    expect(applied.resultPolicy.order).toBe("random");
  });

  it("local validation covers title, description, query and cap", () => {
    const draft = defaultDraft();
    draft.title = "";
    draft.description = "x".repeat(2001);
    draft.mqlQuery = "";
    draft.resultPolicy = { order: "random", maxTracks: 1001 };
    const errors = validateDraftLocal(draft);
    expect(errors.title).toBeDefined();
    expect(errors.description).toBeDefined();
    expect(errors.mqlQuery).toBeDefined();
    expect(errors.maxTracks).toBeDefined();
  });
});

describe("serialization boundaries", () => {
  it("omits an empty create description but clears an existing update description", () => {
    const draft = { ...defaultDraft(), title: " Tidal ", description: "  " };
    const create = createBody(draft);
    expect(create.title).toBe("Tidal");
    expect("description" in create).toBe(false);
    const update = catalogUpdateBody(draft, 7);
    expect(update.description).toBeNull();
    expect(update.revision).toBe(7);
  });

  it("clears a stored personal description and omits an absent one", () => {
    const draft = { ...defaultDraft(), title: "Title", description: "" };
    const clearing = personalUpdateBody(draft, 4, { description: "old" });
    expect(clearing.description).toBeNull();
    const absent = personalUpdateBody(draft, 4, { description: null });
    expect("description" in absent).toBe(false);
  });

  it("preview body carries policy but never an account target", () => {
    const body = previewBody({
      ...defaultDraft(),
      title: "Preview",
      mqlQuery: "preference.rating > 0",
    });
    expect(body.mqlQuery).toBe("preference.rating > 0");
    expect(JSON.stringify(body)).not.toMatch(/account|userId/i);
  });

  it("reports draft differences without inventing fields", () => {
    const local = { ...draftFromDefinition(definition()), title: "Changed" };
    const differences = describeDraftDifferences(
      local,
      draftFromDefinition(definition()),
    );
    expect(differences).toEqual(["Title"]);
  });
});

describe("UTF-8 diagnostics", () => {
  it("maps byte offsets for emoji, combining marks and non-Latin text", () => {
    const cases = [
      { text: "preference.favorite = true", marker: "true" },
      { text: 'genre = "🎵jazz" and rating > 0', marker: "jazz" },
      { text: 'genre = "e\u0301te\u0301"', marker: "e\u0301te\u0301" },
      { text: 'genre = "日本語"', marker: "日本語" },
    ];
    for (const { text, marker } of cases) {
      const byteStart = utf8ByteLength(text.slice(0, text.indexOf(marker)));
      const byteEnd = byteStart + utf8ByteLength(marker);
      const index = byteOffsetToCodeUnitIndex(text, byteStart);
      expect(text.slice(index, index + marker.length)).toBe(marker);
      const position = diagnosticPosition(text, byteStart, byteEnd);
      expect(position.start).toBe(text.indexOf(marker));
      expect(text.slice(position.start, position.end)).toBe(marker);
    }
  });

  it("clamps an offset inside a multi-byte character to a character boundary", () => {
    const text = "a🎵b";
    const position = byteOffsetToCodeUnitIndex(text, 2);
    expect(position).toBe(1);
    expect(text.slice(0, position)).not.toContain("\uFFFD");
    expect(byteOffsetToCodeUnitIndex(text, 999)).toBe(text.length);
  });

  it("reports a line and column for a diagnostic", () => {
    const text = "a = true\nb = false";
    const offset = utf8ByteLength("a = true\n");
    const position = diagnosticPosition(text, offset, offset + 1);
    expect(position.line).toBe(2);
    expect(position.column).toBe(1);
  });
});

describe("filenames and import detection", () => {
  it("sanitizes title-derived stems and keeps the two suffixes distinct", () => {
    expect(sanitizeFilenameStem("../../etc/passwd")).not.toContain("/");
    expect(sanitizeFilenameStem("Bad\u0000Name")).not.toContain("\u0000");
    expect(definitionFilename("Your Favorites")).toBe(
      "Your Favorites.dynamic-playlist.json",
    );
    expect(snapshotFilename("Your Favorites")).toBe(
      "Your Favorites.playlist-snapshot.json",
    );
    expect(definitionFilename("日本語")).toBe("dynamic-playlist.dynamic-playlist.json");
  });

  it("keeps only an uploaded basename", () => {
    expect(displayBasename("C:\\Users\\a\\list.json")).toBe("list.json");
    expect(displayBasename("/tmp/list.json")).toBe("list.json");
  });

  it("rejects oversized and malformed import documents", () => {
    const oversized = `{"a":"${"x".repeat(MAX_IMPORT_BYTES)}"}`;
    expect(parseImportText(oversized)).toMatchObject({ ok: false });
    expect(parseImportText("not json")).toMatchObject({ ok: false });
    expect(parseImportText("[1,2]")).toMatchObject({ ok: false });
    expect(parseImportText('{"title":"ok"}')).toMatchObject({ ok: true });
  });

  it("detects a static snapshot and explains the CLI path", () => {
    const snapshot = detectSnapshot({
      schema: "melodee-playlist-snapshot/1",
      kind: "static",
      source: { namespace: "melodee", instance: "a", id: "id" },
      entries: [],
    });
    expect(snapshot.isSnapshot).toBe(true);
    expect(snapshot.explanation).toMatch(/static/i);
    expect(snapshot.explanation).toMatch(/CLI/i);
    expect(detectSnapshot({ schema: "melodee-dynamic-playlist/1" }).isSnapshot).toBe(
      false,
    );
  });
});

describe("policy and duration display", () => {
  it("labels a legacy policy and explicit policies", () => {
    expect(policyLabel(null)).toBe("Legacy result policy");
    expect(policyLabel({ order: "play_count_desc", maxTracks: 100 })).toBe(
      "Most played · 100 Tracks",
    );
  });

  it("never renders unknown durations as known zero", () => {
    const page = evaluationPage({
      resultCount: 3,
      knownDurationMillis: 0,
      unknownDurationCount: 3,
    });
    expect(
      durationCoverageLabel(
        page.resultCount,
        page.knownDurationMillis,
        page.unknownDurationCount,
      ),
    ).toBe("Duration unknown for all 3 evaluated Tracks");
    expect(durationCoverageLabel(2, 120_000, 1)).toContain(
      "1 Track with unknown duration",
    );
    expect(durationCoverageLabel(0, 0, 0)).toBe("No evaluated Tracks");
  });

  it("bounds a copy title to 200 characters", () => {
    const title = copyTitle("x".repeat(250));
    expect(Array.from(title)).toHaveLength(200);
  });
});
