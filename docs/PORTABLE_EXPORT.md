# Homebase — Portable export format

**M7 initial implementation.** Settings can export active tasks, journal entries and financial transactions. The recovery harness uses its own snapshot format. [M0 plan](M0_PLAN.md) · [Product privacy requirements](PROJECT_BRIEF.md#30-local-first-reliability-and-privacy)

## Purpose

A portable export is a copy of user-selected records that can be read using ordinary JSON and file tools, without a Homebase database, an account or a network connection. It may cover a subset of the profile. The user chooses whether to share the copy.

Recovery snapshots preserve the complete supported profile and are intended for staged replacement of a local database. A portable export has its own format identifier and contains a typed projection of user data. The recovery harness accepts its SQLite snapshot format only. A future portable importer must validate and preview a merge before applying it through typed application services. [Architecture](ARCHITECTURE.md#9-storage-and-operations)

## Format v1

An export is a directory containing UTF-8 `data.json` and `attachments.json`, both required. The directory may also contain the file bytes listed in `attachments.json`. A directory keeps files readable without an archive library. The two JSON documents use explicit format names, positive integer versions, and no duplicate object keys.

| Field in `data.json` | Meaning |
|---|---|
| `format` and `version` | `homebase.portable-export` and `1` |
| `exportedAtMs` | Creation instant in UTC epoch milliseconds |
| `sourceSchemaVersion` | Source SQLite migration version for diagnostics. Readers decode with the export and record versions. |
| `records` | Objects with `type`, `id`, `version` and a typed `data` payload. Each `(type, id)` pair occurs once. |
| `relationships` | Objects with `kind`, `from`, and `to`. Each endpoint identifies a record by `type` and `id`. Each relationship kind defines its allowed source and target types. |
| `attachmentManifest` | The fixed relative path `attachments.json` |

Each record type defines its own payload version and field semantics. New types and relationship kinds are registered when those domains ship. A future writer increments the enclosing version for incompatible envelope changes and the record version for incompatible payload changes. Readers should report unsupported versions or types explicitly. An importer must reject unsupported content before making changes unless it offers a reviewed, validated partial import that excludes that content.

Use stable domain UUIDs for repeatable record identities rather than SQLite row IDs or filenames. The singleton Settings record uses the reserved identifier `preferences`. Future resources, task placements and widgets keep their own IDs, and relationships reference shared records. For example, a future `board_item_resource` relationship can link a `board_item` record to a `resource` record. Two placements can reference the same resource. Credential or provider account identifiers are excluded. [Data model](DATA_MODEL.md#conventions)

Timestamp fields ending in `AtMs` use UTC epoch milliseconds. Date-only fields use `YYYY-MM-DD`. Store local recurring times with their IANA timezone when a type supports recurrence. JSON numeric timestamps and counts must be safe integers for JavaScript readers. Later record types that require larger exact integers can define decimal string encodings. [Date and time decision](DECISIONS.md)

### Illustrative M0 Settings export

This example describes the supported preference values that a future writer could project from the M0 schema. Transaction revisions, paths and private activity rows are excluded. Importing an activity recording preference would require a separate explicit choice in the destination.

`data.json`

```json
{
  "format": "homebase.portable-export",
  "version": 1,
  "exportedAtMs": 1797350400000,
  "sourceSchemaVersion": 2,
  "records": [
    {
      "type": "settings",
      "id": "preferences",
      "version": 1,
      "data": {
        "theme": "system",
        "recordActivity": false
      }
    }
  ],
  "relationships": [],
  "attachmentManifest": "attachments.json"
}
```

`attachments.json`

```json
{
  "format": "homebase.attachment-manifest",
  "version": 1,
  "files": []
}
```

When attachments are supported, an `attachment` record supplies an ID and user-visible metadata. Its manifest entry contains `id`, `path`, `byteLength` and `sha256`. The unique path has the exact form `files/<attachment UUID>` and the hash is 64 lowercase hexadecimal characters. An attachment record must match exactly one file entry. User-selected display names can be included as metadata with the same consent rules as record content. Paths come from opaque IDs. Reading an export requires validating bounds, canonical paths, regular-file status, lengths and hashes. Readers reject symlinks, traversal, unlisted file references, missing bytes and duplicates. Hashes detect file damage. They do not authenticate the sender.

## Implemented scope

Settings previews record counts before writing. The user can export any combination of active tasks, active journal entries and active transactions. Journal entries, financial data and attached files require explicit consent. If record counts or total attachment bytes change after preview, export asks for a fresh preview.

| Record type | Version 1 data fields |
|---|---|
| `task` | `title`, `status`, `stage`, `priority`, `dueDate`, `plannedDate`, `completedAtMs` |
| `journal_entry` | `localDate`, `entryType`, `title`, `body`, `privacy`, `mood`, `energy` |
| `attachment` | `name`, `mimeType` |
| `transaction` | `localDate`, `kind`, `currency`, `amountMinor` as an exact decimal string, `description`, `notes` |

The writer publishes a new `export-<UUID>` directory under the profile’s private `exports` folder. Settings can reveal that folder in Finder. When requested, it includes verified files linked to the active tasks and journal entries in the selection. A shared attachment appears once under `files/<UUID>`. Missing or damaged files stop publication so the user can fix the file or save again with attachments off.

| Relationship | From | To |
|---|---|---|
| `task_parent` | Child task | Parent task |
| `task_dependency` | Task | Prerequisite task |
| `journal_task` | Journal entry | Linked task |
| `task_attachment` | Task | Attachment |
| `journal_attachment` | Journal entry | Attachment |

All relationship endpoints appear in `records`. Archived records, links to omitted record types, other record types and portable import remain open. The writer limits an export to 50,000 records, 100,000 relationships, 32 MiB of record and relationship JSON, and 1 GiB of attachment bytes.

## Selection and privacy

- Build the export projection in Rust from a consistent read of SQLite and managed files. Use explicit field allowlists and apply privacy rules to record data, related records and attachment metadata. Search caches, raw SQLite files, device paths, provider credentials and integration secrets stay in the profile.
- Preview the selected scope and destination before writing. Require explicit consent when the selection includes sensitive content such as journal entries, private history, financial data, original captures or attachments. Export locally and leave sharing to the user.
- Drop relationships whose endpoints are outside the approved selection. Drop optional reference fields and derived text that would expose excluded targets. If a record needs an excluded private target to be meaningful, omit the record and explain that in the local preview. Preserve only relationships whose endpoints are present in the export. Existing external copies retain what was shared.
- Stage all files together and publish the directory only after validation. If cancelled or interrupted before publication, discard the staged files or let the next run clean them up. Surface failures without changing the source profile. Select a new destination if the intended directory already exists.

## Verification when implemented

Check an offline Settings export against the example and verify that a JSON reader can use it without the SQLite database. For each later type, verify version handling, stable IDs and typed relationships. Exercise scoped exports with private linked records and attachments. Verify rejection of unsupported versions, duplicate IDs, missing files, modified bytes and unsafe paths. Confirm cancellation leaves neither a visible partial export nor changes to the source profile.
