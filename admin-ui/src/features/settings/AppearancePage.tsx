import type { ReactNode } from "react";
import {
  IconCheck,
  IconDeviceLaptop,
  IconLayoutList,
  IconMoon,
  IconSun,
  IconTable,
} from "@tabler/icons-react";
import { PageHeader, Panel } from "../../design-system/layout";
import {
  useAppearance,
  type AppearanceMode,
  type TableDensity,
} from "../../app/AppearanceProvider";
import { usePageTitle } from "../../shared/usePageTitle";
import { LinkButton } from "../../design-system/Button";
import { authUi } from "../../app/auth-ui";

const OPTIONS: ReadonlyArray<{
  value: AppearanceMode;
  label: string;
  description: string;
  icon: ReactNode;
}> = [
  {
    value: "system",
    label: "System",
    description: "Follow the operating system preference and update when it changes.",
    icon: <IconDeviceLaptop size={18} />,
  },
  {
    value: "light",
    label: "Light",
    description: "Always use the light Operations palette.",
    icon: <IconSun size={18} />,
  },
  {
    value: "dark",
    label: "Dark",
    description: "Always use the dark Operations palette.",
    icon: <IconMoon size={18} />,
  },
];

const DENSITY_OPTIONS: ReadonlyArray<{
  value: TableDensity;
  label: string;
  description: string;
  icon: ReactNode;
}> = [
  {
    value: "comfortable",
    label: "Comfortable",
    description: "44 px table rows. The default for editorial review and reading.",
    icon: <IconTable size={18} />,
  },
  {
    value: "compact",
    label: "Compact",
    description: "36 px table rows for scanning dense operational lists.",
    icon: <IconLayoutList size={18} />,
  },
];

export function AppearancePage() {
  const { mode, resolved, setMode, density, setDensity } = useAppearance();
  usePageTitle("Appearance & Preferences");
  return (
    <>
      <PageHeader
        title="Appearance & Preferences"
        description="Choose how the administration interface is displayed. This preference is stored locally in this browser only."
      />
      <div className="split">
        <div className="stack">
          <Panel title="Theme mode" icon={<IconSun size={17} />}>
            <fieldset className="fieldset">
              <legend className="visually-hidden">Theme mode</legend>
              <div className="stack-sm">
                {OPTIONS.map((option) => (
                  <label
                    key={option.value}
                    className="listrow"
                    style={{
                      border: `1px solid ${mode === option.value ? "var(--primary)" : "var(--border)"}`,
                      borderRadius: 8,
                      cursor: "pointer",
                      background:
                        mode === option.value ? "var(--selected)" : "var(--surface)",
                    }}
                  >
                    <input
                      type="radio"
                      name="appearance-mode"
                      value={option.value}
                      checked={mode === option.value}
                      onChange={() => setMode(option.value)}
                      style={{ marginTop: 4, accentColor: "var(--primary)" }}
                    />
                    <span className="grow">
                      <strong style={{ display: "flex", alignItems: "center", gap: 6 }}>
                        {option.icon} {option.label}
                        {mode === option.value ? (
                          <span className="status primary">
                            <IconCheck size={12} aria-hidden="true" /> Selected
                          </span>
                        ) : null}
                      </strong>
                      <p>{option.description}</p>
                    </span>
                  </label>
                ))}
              </div>
            </fieldset>
            <p className="form-note" style={{ marginTop: 14 }}>
              Current resolved theme: <strong>{resolved}</strong>. The preference is
              applied before first paint to avoid a flash. No server request is made and
              no credential is stored.
            </p>
          </Panel>

          <Panel title="Table density" icon={<IconTable size={17} />}>
            <fieldset className="fieldset">
              <legend className="visually-hidden">Table density</legend>
              <div className="stack-sm">
                {DENSITY_OPTIONS.map((option) => (
                  <label
                    key={option.value}
                    className="listrow"
                    style={{
                      border: `1px solid ${density === option.value ? "var(--primary)" : "var(--border)"}`,
                      borderRadius: 8,
                      cursor: "pointer",
                      background:
                        density === option.value ? "var(--selected)" : "var(--surface)",
                    }}
                  >
                    <input
                      type="radio"
                      name="table-density"
                      value={option.value}
                      checked={density === option.value}
                      onChange={() => setDensity(option.value)}
                      style={{ marginTop: 4, accentColor: "var(--primary)" }}
                    />
                    <span className="grow">
                      <strong style={{ display: "flex", alignItems: "center", gap: 6 }}>
                        {option.icon} {option.label}
                        {density === option.value ? (
                          <span className="status primary">
                            <IconCheck size={12} aria-hidden="true" /> Selected
                          </span>
                        ) : null}
                      </strong>
                      <p>{option.description}</p>
                    </span>
                  </label>
                ))}
              </div>
            </fieldset>
            <p className="form-note" style={{ marginTop: 14 }}>
              Table density changes row height only. It never hides a column, changes a
              status or alters data retrieval.
            </p>
          </Panel>
        </div>
        <div className="stack">
          <Panel title="Preview" icon={<IconSun size={17} />}>
            <div className="stack-sm">
              <div>
                <div className="small muted">Primary action</div>
                <div className="button-row" style={{ marginTop: 6 }}>
                  <span className="btn primary">Primary</span>
                  <span className="btn">Secondary</span>
                  <span className="btn danger">Destructive</span>
                </div>
              </div>
              <div>
                <div className="small muted">Status text and dot</div>
                <div className="button-row" style={{ marginTop: 6 }}>
                  <span className="status success">
                    <span className="dot" />
                    Healthy
                  </span>
                  <span className="status warning">
                    <span className="dot" />
                    Pending
                  </span>
                  <span className="status danger">
                    <span className="dot" />
                    Failed
                  </span>
                  <span className="status info">
                    <span className="dot" />
                    Running
                  </span>
                </div>
              </div>
              <div>
                <div className="small muted">Data surface</div>
                <div className="table-scroll" style={{ marginTop: 6 }}>
                  <table>
                    <thead>
                      <tr>
                        <th scope="col">Track</th>
                        <th scope="col">State</th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr>
                        <td>Example surface</td>
                        <td>
                          <span className="status success">
                            <span className="dot" />
                            Ready
                          </span>
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
              </div>
            </div>
          </Panel>
          <Panel title="Related preferences">
            <div className="stack-sm">
              <LinkButton to="/settings/notifications">
                Notification preferences &amp; inbox
              </LinkButton>
              <a className="btn" href={authUi.account}>
                Account &amp; security (Auth UI)
              </a>
            </div>
          </Panel>
        </div>
      </div>
    </>
  );
}
