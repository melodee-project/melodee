import { useMemo } from "react";

export type ChartDatum = { label: string; value: number };

function niceMax(value: number): number {
  if (value <= 0) return 1;
  const exponent = Math.floor(Math.log10(value));
  const base = 10 ** exponent;
  const normalized = value / base;
  const step = normalized <= 1 ? 1 : normalized <= 2 ? 2 : normalized <= 5 ? 5 : 10;
  return step * base;
}

/**
 * Direct-value bar chart. Values come only from the API response; there is no
 * interpolation, smoothing, invented trend or axis without a labelled unit. The
 * same values are available as a native table for assistive technology.
 */
export function BarChart({
  data,
  unit,
  ariaLabel,
  height = 200,
}: {
  data: readonly ChartDatum[];
  unit: string;
  ariaLabel: string;
  height?: number;
}) {
  const max = useMemo(
    () => niceMax(Math.max(0, ...data.map((item) => item.value))),
    [data],
  );
  const plotHeight = height - 36;
  const width = 720;
  const barGap = 10;
  const left = 52;
  const right = 12;
  const plotWidth = width - left - right;
  const slot = data.length > 0 ? plotWidth / data.length : plotWidth;
  const barWidth = Math.max(2, slot - barGap);
  const ticks = [0, 0.25, 0.5, 0.75, 1];

  if (data.length === 0) {
    return <div className="muted-block">No chart values were returned.</div>;
  }

  return (
    <div>
      <svg
        className="chart"
        viewBox={`0 0 ${width} ${height}`}
        role="img"
        aria-label={`${ariaLabel}. ${data.length} categories; maximum ${max} ${unit}.`}
      >
        {ticks.map((tick) => {
          const y = 8 + plotHeight - tick * plotHeight;
          return (
            <g key={tick}>
              <line className="gridline" x1={left} x2={width - right} y1={y} y2={y} />
              <text x={left - 8} y={y + 4} textAnchor="end">
                {Math.round(max * tick).toLocaleString()}
              </text>
            </g>
          );
        })}
        {data.map((item, index) => {
          const rawHeight = max > 0 ? (Math.max(0, item.value) / max) * plotHeight : 0;
          const x = left + index * slot + (slot - barWidth) / 2;
          const y = 8 + plotHeight - rawHeight;
          return (
            <g key={`${item.label}-${index}`}>
              <rect
                x={x}
                y={y}
                width={barWidth}
                height={Math.max(1, rawHeight)}
                rx={2}
                fill="var(--chart-1)"
                opacity={0.9}
              >
                <title>{`${item.label}: ${item.value.toLocaleString()} ${unit}`}</title>
              </rect>
              {(index % Math.ceil(data.length / 8) === 0 || data.length <= 12) && (
                <text x={x + barWidth / 2} y={height - 14} textAnchor="middle">
                  {item.label}
                </text>
              )}
            </g>
          );
        })}
      </svg>
      <div className="chart-axis-note">
        Axis unit: {unit}. Bars show returned values only; zero is a scanned zero, not a
        gap.
      </div>
      <details className="chart-table">
        <summary>View values as a table</summary>
        <div className="table-scroll">
          <table>
            <caption>{ariaLabel}</caption>
            <thead>
              <tr>
                <th scope="col">Category</th>
                <th scope="col" className="numeric">
                  {unit}
                </th>
              </tr>
            </thead>
            <tbody>
              {data.map((item) => (
                <tr key={item.label}>
                  <th scope="row">{item.label}</th>
                  <td className="numeric">{item.value.toLocaleString()}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </details>
    </div>
  );
}

/**
 * Direct-value area/line chart. Values come only from the API response; there is
 * no interpolation, smoothing, invented trend or axis without a labelled unit.
 * The same values are available as a native table for assistive technology.
 */
export function LineChart({
  data,
  unit,
  ariaLabel,
  height = 200,
}: {
  data: readonly ChartDatum[];
  unit: string;
  ariaLabel: string;
  height?: number;
}) {
  const max = useMemo(
    () => niceMax(Math.max(0, ...data.map((item) => item.value))),
    [data],
  );
  const plotHeight = height - 36;
  const width = 720;
  const left = 52;
  const right = 12;
  const plotWidth = width - left - right;
  const ticks = [0, 0.25, 0.5, 0.75, 1];

  if (data.length === 0) {
    return <div className="muted-block">No chart values were returned.</div>;
  }

  const points = data.map((item, index) => {
    const ratio = data.length === 1 ? 0.5 : index / (data.length - 1);
    const x = left + ratio * plotWidth;
    const y =
      8 + plotHeight - (max > 0 ? (Math.max(0, item.value) / max) * plotHeight : 0);
    return { x, y, item };
  });
  const polyline = points
    .map((point) => `${point.x.toFixed(1)},${point.y.toFixed(1)}`)
    .join(" ");
  const polygon = `${left},${8 + plotHeight} ${polyline} ${(left + plotWidth).toFixed(1)},${8 + plotHeight}`;
  const labelEvery = Math.ceil(data.length / 8);

  return (
    <div>
      <svg
        className="chart"
        viewBox={`0 0 ${width} ${height}`}
        role="img"
        aria-label={`${ariaLabel}. ${data.length} data points; maximum ${max} ${unit}.`}
      >
        {ticks.map((tick) => {
          const y = 8 + plotHeight - tick * plotHeight;
          return (
            <g key={tick}>
              <line className="gridline" x1={left} x2={width - right} y1={y} y2={y} />
              <text x={left - 8} y={y + 4} textAnchor="end">
                {Math.round(max * tick).toLocaleString()}
              </text>
            </g>
          );
        })}
        <polygon className="fill" points={polygon} />
        <polyline className="line" points={polyline} />
        {points.map((point, index) => (
          <g key={`${point.item.label}-${index}`}>
            <circle cx={point.x} cy={point.y} r={3}>
              <title>{`${point.item.label}: ${point.item.value.toLocaleString()} ${unit}`}</title>
            </circle>
            {(index % labelEvery === 0 || data.length <= 12) && (
              <text x={point.x} y={height - 14} textAnchor="middle">
                {point.item.label}
              </text>
            )}
          </g>
        ))}
      </svg>
      <div className="chart-axis-note">
        Axis unit: {unit}. The line connects returned values only; zero is a scanned
        zero, not a gap.
      </div>
      <details className="chart-table">
        <summary>View values as a table</summary>
        <div className="table-scroll">
          <table>
            <caption>{ariaLabel}</caption>
            <thead>
              <tr>
                <th scope="col">Category</th>
                <th scope="col" className="numeric">
                  {unit}
                </th>
              </tr>
            </thead>
            <tbody>
              {data.map((item) => (
                <tr key={item.label}>
                  <th scope="row">{item.label}</th>
                  <td className="numeric">{item.value.toLocaleString()}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </details>
    </div>
  );
}
