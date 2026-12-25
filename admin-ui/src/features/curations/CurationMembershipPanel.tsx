import { useState } from "react";
import { Link } from "react-router";
import { Checkbox } from "@mantine/core";
import {
  explainAdminAcclaim,
  listAdminArtistCurations,
  listAdminReleaseCurations,
} from "../../api/endpoints";
import type { CurationAcclaimExplanation, CurationCard } from "../../api/types";
import { useApiResource } from "../../shared/useApiResource";
import { Panel, StatusPill } from "../../design-system/layout";
import { AsyncBoundary } from "../../design-system/AsyncBoundary";
import { Button } from "../../design-system/Button";
import { ArtworkThumbnail } from "../catalog/ArtworkThumbnail";
import { collectionLabel, formatAcclaim, preferenceLabel } from "./curationFormat";

function CurationCardTile({
  card,
  fallbackOwner,
}: {
  card: CurationCard;
  fallbackOwner: { kind: "release" | "artist"; id: string };
}) {
  const cover = card.releaseId ? (
    <ArtworkThumbnail ownerKind="release" ownerId={card.releaseId} />
  ) : fallbackOwner.kind === "release" ? (
    <ArtworkThumbnail ownerKind="release" ownerId={fallbackOwner.id} />
  ) : (
    <ArtworkThumbnail ownerKind="curation" ownerId={card.curationId} />
  );
  return (
    <article className="curation-card">
      <div className="curation-card-cover">{cover}</div>
      <div className="curation-card-body">
        <div className="curation-card-rank">
          <Link to={`/library/curations/${card.curationId}`}>
            <strong>{card.curationTitle}</strong>
          </Link>
          <span className="curation-rank">
            {card.rank ? `#${card.rank}` : (card.tier ?? "—")}
          </span>
        </div>
        <div className="muted-block">
          {card.sourceName}
          {card.editionKey ? ` · ${card.editionKey}` : ""}
        </div>
        <div className="chips">
          <StatusPill
            tone={
              card.status === "in_library"
                ? "success"
                : card.status === "missing"
                  ? "danger"
                  : "warning"
            }
            label={collectionLabel(card.status)}
          />
          <span className="chip">{preferenceLabel(card.preference)}</span>
          {card.historical ? <span className="chip">Historical</span> : null}
        </div>
        <div className="curation-card-rank">
          <span className="muted-block">Contribution</span>
          <strong>{formatAcclaim(card.score)}</strong>
        </div>
        {card.globalRank ? (
          <div className="muted-block">Global rank #{card.globalRank}</div>
        ) : null}
      </div>
    </article>
  );
}

export function CurationMembershipPanel({
  owner,
  id,
}: {
  owner: "release" | "artist";
  id: string;
}) {
  const [showAll, setShowAll] = useState(false);
  const [historical, setHistorical] = useState(false);
  const limit = showAll ? 1000 : 9;
  const cards = useApiResource(
    (signal) =>
      owner === "release"
        ? listAdminReleaseCurations(
            id,
            { includeHistorical: historical, limit },
            signal,
          )
        : listAdminArtistCurations(
            id,
            { includeHistorical: historical, limit },
            signal,
          ),
    `curation-membership:${owner}:${id}:${limit}:${historical}`,
  );
  const firstReference = cards.data?.items[0]?.referenceId;
  const explanation = useApiResource(
    (signal) =>
      firstReference
        ? explainAdminAcclaim(firstReference, signal)
        : Promise.resolve(null as CurationAcclaimExplanation | null),
    `curation-membership-acclaim:${firstReference ?? "none"}`,
    { enabled: Boolean(firstReference) },
  );
  const data = cards.data;
  const featured = data?.total ?? 0;
  const first = data?.items[0];
  const grouped =
    owner === "artist"
      ? Array.from(
          (data?.items ?? [])
            .reduce<Map<string, { title: string; cards: CurationCard[] }>>(
              (map, card) => {
                const key = card.releaseId ?? "unlinked";
                const entry = map.get(key) ?? {
                  title: card.releaseTitle ?? "Unlinked reference",
                  cards: [],
                };
                entry.cards.push(card);
                map.set(key, entry);
                return map;
              },
              new Map(),
            )
            .entries(),
        )
      : null;
  return (
    <Panel
      title={
        featured > 0
          ? `Featured in ${featured} Curation${featured === 1 ? "" : "s"}`
          : "Curation memberships"
      }
      actions={
        <div className="curation-toolbar">
          <Checkbox
            label="Include historical"
            checked={historical}
            onChange={(event) => {
              setHistorical(event.currentTarget.checked);
              setShowAll(false);
            }}
          />
          {data && data.total > 9 ? (
            <Button compact onClick={() => setShowAll(!showAll)}>
              {showAll ? "Show first 9" : `View all ${data.total}`}
            </Button>
          ) : null}
        </div>
      }
    >
      <AsyncBoundary
        status={cards.status}
        error={cards.error}
        data={data}
        onRetry={cards.reload}
        forbiddenCapability="admin_catalog"
        loadingLabel="Loading Curation memberships"
        isEmpty={data !== null && data.items.length === 0}
        emptyTitle="Not featured in a Curation"
        emptyBody="This Release has no confirmed Curation membership. Import or link a Curation to add one."
      >
        {data && first ? (
          <div className="stack">
            <div className="chips">
              {first.globalScore ? (
                <span className="chip">
                  Global Acclaim {formatAcclaim(first.globalScore)}
                </span>
              ) : null}
              {first.globalRank ? (
                <span className="chip">Global rank #{first.globalRank}</span>
              ) : null}
              {explanation.data?.accolades.map((accolade) => (
                <StatusPill key={accolade} tone="info" label={accolade} />
              ))}
            </div>
            {grouped ? (
              grouped.map(([key, group]) => (
                <section key={key}>
                  <h3>{group.title}</h3>
                  <div className="curation-grid" style={{ padding: 0 }}>
                    {group.cards.map((card) => (
                      <CurationCardTile
                        key={`${card.curationId}-${card.referenceId}`}
                        card={card}
                        fallbackOwner={{ kind: owner, id }}
                      />
                    ))}
                  </div>
                </section>
              ))
            ) : (
              <div className="curation-grid" style={{ padding: 0 }}>
                {data.items.map((card) => (
                  <CurationCardTile
                    key={`${card.curationId}-${card.entryId}`}
                    card={card}
                    fallbackOwner={{ kind: owner, id }}
                  />
                ))}
              </div>
            )}
          </div>
        ) : null}
      </AsyncBoundary>
    </Panel>
  );
}
