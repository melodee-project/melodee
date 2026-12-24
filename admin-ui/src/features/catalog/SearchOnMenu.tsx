import { useEffect, useState } from "react";
import { Menu, Modal, TextInput } from "@mantine/core";
import {
  IconArrowDown,
  IconArrowUp,
  IconChevronDown,
  IconExternalLink,
  IconPlus,
  IconRestore,
  IconSettings,
  IconTrash,
  IconWorldSearch,
} from "@tabler/icons-react";
import { Button } from "../../design-system/Button";
import { useToast } from "../../design-system/Toast";

export interface SearchEngine {
  id: string;
  name: string;
  urlTemplate: string;
}

export const DEFAULT_SEARCH_ENGINES: ReadonlyArray<SearchEngine> = [
  {
    id: "google",
    name: "Google",
    urlTemplate: "https://www.google.com/search?q={query}",
  },
  {
    id: "duckduckgo",
    name: "DuckDuckGo",
    urlTemplate: "https://duckduckgo.com/?q={query}",
  },
  {
    id: "brave",
    name: "Brave",
    urlTemplate: "https://search.brave.com/search?q={query}",
  },
  {
    id: "bing",
    name: "Bing",
    urlTemplate: "https://www.bing.com/search?q={query}",
  },
];

const STORAGE_KEY = "melodee.admin.searchEngines.v1";
const CHANGE_EVENT = "melodee:search-engines-changed";

export function isValidSearchTemplate(template: string): boolean {
  const trimmed = template.trim();
  if (!trimmed.includes("{query}")) return false;
  try {
    const parsed = new URL(trimmed.replace("{query}", "test"));
    return parsed.protocol === "https:" || parsed.protocol === "http:";
  } catch {
    return false;
  }
}

export function buildSearchUrl(template: string, query: string): string {
  return template.replace("{query}", encodeURIComponent(query.trim()));
}

export function loadSearchEngines(): SearchEngine[] {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_SEARCH_ENGINES.map((engine) => ({ ...engine }));
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) {
      return DEFAULT_SEARCH_ENGINES.map((engine) => ({ ...engine }));
    }
    const valid = parsed.filter(
      (item): item is SearchEngine =>
        typeof item === "object" &&
        item !== null &&
        typeof (item as SearchEngine).id === "string" &&
        typeof (item as SearchEngine).name === "string" &&
        (item as SearchEngine).name.trim().length > 0 &&
        typeof (item as SearchEngine).urlTemplate === "string" &&
        isValidSearchTemplate((item as SearchEngine).urlTemplate),
    );
    return valid.length > 0
      ? valid
      : DEFAULT_SEARCH_ENGINES.map((engine) => ({ ...engine }));
  } catch {
    return DEFAULT_SEARCH_ENGINES.map((engine) => ({ ...engine }));
  }
}

export function saveSearchEngines(engines: SearchEngine[]): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(engines));
  } catch {
    // Ignore storage quota or private-mode errors.
  }
  window.dispatchEvent(new Event(CHANGE_EVENT));
}

export function SearchOnMenu({
  query,
  disabled = false,
}: {
  query: string;
  disabled?: boolean;
}) {
  const { notify } = useToast();
  const [engines, setEngines] = useState<SearchEngine[]>(() => loadSearchEngines());
  const [configuring, setConfiguring] = useState(false);
  const [draft, setDraft] = useState<SearchEngine[]>([]);
  const [newName, setNewName] = useState("");
  const [newTemplate, setNewTemplate] = useState("");
  const [formError, setFormError] = useState<string | null>(null);

  useEffect(() => {
    const onChange = () => setEngines(loadSearchEngines());
    window.addEventListener(CHANGE_EVENT, onChange);
    window.addEventListener("storage", onChange);
    return () => {
      window.removeEventListener(CHANGE_EVENT, onChange);
      window.removeEventListener("storage", onChange);
    };
  }, []);

  const trimmedQuery = query.trim();
  const menuDisabled = disabled || trimmedQuery.length === 0;

  const openConfig = () => {
    setDraft(engines.map((engine) => ({ ...engine })));
    setNewName("");
    setNewTemplate("");
    setFormError(null);
    setConfiguring(true);
  };

  const addEngine = () => {
    const name = newName.trim();
    const urlTemplate = newTemplate.trim();
    if (!name) {
      setFormError("Enter a search engine name.");
      return;
    }
    if (!isValidSearchTemplate(urlTemplate)) {
      setFormError(
        "URL template must start with http:// or https:// and include {query}.",
      );
      return;
    }
    const id = `${name.toLowerCase().replace(/[^a-z0-9]+/g, "-")}-${Date.now()}`;
    setDraft((prev) => [...prev, { id, name, urlTemplate }]);
    setNewName("");
    setNewTemplate("");
    setFormError(null);
  };

  const moveEngine = (index: number, delta: -1 | 1) => {
    setDraft((prev) => {
      const target = index + delta;
      if (target < 0 || target >= prev.length) return prev;
      const next = [...prev];
      const [item] = next.splice(index, 1);
      if (item) next.splice(target, 0, item);
      return next;
    });
  };

  const removeEngine = (index: number) => {
    setDraft((prev) => prev.filter((_, i) => i !== index));
  };

  const resetDefaults = () => {
    setDraft(DEFAULT_SEARCH_ENGINES.map((engine) => ({ ...engine })));
    setFormError(null);
  };

  const saveConfig = () => {
    if (draft.length === 0) {
      setFormError("Keep at least one search engine.");
      return;
    }
    saveSearchEngines(draft);
    setEngines(draft);
    setConfiguring(false);
    notify({ tone: "success", title: "Search engines updated" });
  };

  const labelPreview =
    trimmedQuery.length > 28 ? `${trimmedQuery.slice(0, 27)}…` : trimmedQuery;

  return (
    <>
      <Menu position="bottom-end" width={235} disabled={menuDisabled}>
        <Menu.Target>
          <Button
            variant="secondary"
            disabled={menuDisabled}
            icon={<IconWorldSearch size={15} />}
          >
            <span
              style={{
                display: "inline-flex",
                alignItems: "center",
                gap: 4,
              }}
            >
              Search On
              <IconChevronDown size={14} aria-hidden="true" />
            </span>
          </Button>
        </Menu.Target>
        <Menu.Dropdown className="menu-surface">
          <Menu.Label className="menu-label">
            Search &ldquo;{labelPreview}&rdquo;
          </Menu.Label>
          {engines.map((engine) => (
            <Menu.Item
              key={engine.id}
              component="a"
              href={buildSearchUrl(engine.urlTemplate, trimmedQuery)}
              target="_blank"
              rel="noopener noreferrer"
              rightSection={<IconExternalLink size={13} aria-hidden="true" />}
            >
              {engine.name}
            </Menu.Item>
          ))}
          <Menu.Divider />
          <Menu.Item
            leftSection={<IconSettings size={14} aria-hidden="true" />}
            onClick={openConfig}
          >
            Configure search engines…
          </Menu.Item>
        </Menu.Dropdown>
      </Menu>

      <Modal
        opened={configuring}
        onClose={() => setConfiguring(false)}
        title="Configure search engines"
        size="lg"
      >
        <div className="stack">
          <p className="small subtle">
            Configure the search engines shown in the <strong>Search On</strong> menu on
            Artist and Release pages. Use <code>{"{query}"}</code> where the Artist or
            Release search text should be inserted.
          </p>

          <ul className="stack-sm" style={{ listStyle: "none", padding: 0, margin: 0 }}>
            {draft.map((engine, index) => (
              <li
                key={engine.id}
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 10,
                  padding: "8px 10px",
                  border: "1px solid var(--border)",
                  borderRadius: 8,
                }}
              >
                <div style={{ minWidth: 0, flex: 1 }}>
                  <div className="row-strong">{engine.name}</div>
                  <div
                    className="tiny mono subtle"
                    style={{
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                    title={engine.urlTemplate}
                  >
                    {engine.urlTemplate}
                  </div>
                </div>
                <div className="button-row">
                  <Button
                    compact
                    iconOnly
                    aria-label={`Move ${engine.name} up`}
                    disabled={index === 0}
                    icon={<IconArrowUp size={14} />}
                    onClick={() => moveEngine(index, -1)}
                  />
                  <Button
                    compact
                    iconOnly
                    aria-label={`Move ${engine.name} down`}
                    disabled={index === draft.length - 1}
                    icon={<IconArrowDown size={14} />}
                    onClick={() => moveEngine(index, 1)}
                  />
                  <Button
                    compact
                    iconOnly
                    variant="danger"
                    aria-label={`Remove ${engine.name}`}
                    disabled={draft.length <= 1}
                    icon={<IconTrash size={14} />}
                    onClick={() => removeEngine(index)}
                  />
                </div>
              </li>
            ))}
          </ul>

          <div
            className="stack-sm"
            style={{
              padding: "12px",
              border: "1px solid var(--border)",
              borderRadius: 8,
            }}
          >
            <div className="row-strong small">Add search engine</div>
            <div className="grid2">
              <TextInput
                label="Name"
                placeholder="e.g. Discogs"
                value={newName}
                onChange={(event) => setNewName(event.currentTarget.value)}
              />
              <TextInput
                label="URL template"
                placeholder="https://www.discogs.com/search/?q={query}"
                value={newTemplate}
                onChange={(event) => setNewTemplate(event.currentTarget.value)}
              />
            </div>
            {formError ? (
              <p className="small" style={{ color: "var(--danger)" }}>
                {formError}
              </p>
            ) : null}
            <div className="button-row">
              <Button
                compact
                variant="secondary"
                icon={<IconPlus size={14} />}
                onClick={addEngine}
              >
                Add engine
              </Button>
            </div>
          </div>

          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              gap: 10,
            }}
          >
            <Button
              variant="secondary"
              icon={<IconRestore size={14} />}
              onClick={resetDefaults}
            >
              Reset defaults
            </Button>
            <div className="button-row">
              <Button variant="secondary" onClick={() => setConfiguring(false)}>
                Cancel
              </Button>
              <Button variant="primary" onClick={saveConfig}>
                Save
              </Button>
            </div>
          </div>
        </div>
      </Modal>
    </>
  );
}
