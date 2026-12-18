import { humanizeToken } from "../../shared/format";

const REASON_DESCRIPTIONS: Record<string, string> = {
  "source.incomplete":
    "Required release or Track metadata could not be determined from the source evidence.",
  required_field_missing:
    "A required metadata field is missing from the source or its evidence.",
  "ingest.required_field_missing":
    "A required metadata field is missing from the source or its evidence.",
  track_title: "The Track title is missing or invalid.",
  "ingest.track_title_invalid": "The Track title is missing or invalid.",
  "ingest.release_title_invalid": "The Release title is missing or invalid.",
  "ingest.membership_variant_conflict":
    "Another Track already occupies this Release disc/position.",
  "ingest.identity_ambiguous": "The source matches more than one catalog identity.",
  "ingest.identity_conflict": "The source conflicts with an existing catalog identity.",
  "ingest.track_credit_unresolved": "Track artist credits could not be resolved.",
  "ingest.source_unsupported": "The source format is not supported for ingestion.",
  "media.unsupported": "The source format is not supported for ingestion.",
  "media.tool_failed": "Media conversion failed.",
  "media.output_invalid": "Media conversion output failed verification.",
  "ingest.source_changed":
    "The source changed while ingestion was running; it will be re-evaluated once stable.",
  "content.excluded":
    "The source is excluded spoken-word/audiobook content, not a music release.",
  "root.audio_file":
    "A loose audio file directly in the drop root is ignored; move it into its own release folder.",
  "root.audiobook_container":
    "An .m4b audiobook container in the drop root is outside the music catalog and ignored.",
  "root.downloader_state":
    "A downloader state file in the drop root is not media and is ignored.",
  "root.metadata_or_artwork":
    "A loose metadata or artwork file in the drop root is ignored.",
  "root.non_media": "A loose non-media file in the drop root is ignored.",
};

export function reviewReasonLabel(code: string): string {
  return humanizeToken(code);
}

export function reviewReasonDescription(code: string): string {
  return (
    REASON_DESCRIPTIONS[code] ??
    "The server reported this reason code while evaluating the source."
  );
}
