# Contract — Project XML

## Version 1

`blueData` has zero or one `clips` child. The canonical writer emits it immediately after `score` when scenes exist or either launch setting differs from its default. It leaves the existing project-version attribute and every pre-existing section under the current writer's control. Read the section in any position in the root. Both raw and canonical project child allowlists must recognize it.

| Element | Attributes | Children |
| --- | --- | --- |
| `clips` | Required `version="1"`, optional `launchQuantization` and `launchMode` | Zero or more `scene` in authored order. An empty section with both defaults normalizes to omission. |
| `scene` | Required `id`, `name`, `color` | Zero or more `stop` or `clip`. Empty rows persist. |
| `stop` | Required `groupId`, `trackId` | None. |
| `clip` | Required `id`, `groupId`, `trackId`, `mode` | Exactly one existing `audioClip` or registered, Track-compatible `soundObject` subtree. |

The launch grid defaults to `1 bar`. Accepted values are `1 bar`, `1/2`, `1/4`, `1/8`, `1/16`, and `None`. Writers omit the default attribute. The independent `launchMode` accepts `triggerFromStart`, `legatoFromClip`, and `legatoFromProject`. An absent mode means `triggerFromStart`. The writer omits each default independently. Unsupported values produce a load diagnostic.

An absent cell means Keep Playing. A scene's color is six RGB hex digits prefixed by `#`, written in lowercase. Accept either hex letter case. Require a nonblank scene name and nonblank IDs. Compare IDs exactly. The writer uses numeric character references for tabs, newlines and carriage returns in attributes so XML normalization preserves them on read. Mode is exactly `oneShot` or `loop`. Canonicalize sparse cell order by root Score group order, then Track order. Row order is the scene child order. Clip name, color and duration are authored on the nested item. The payload's outer start is zero, its resolved duration is finite and positive, and file-backed AudioClip has a nonblank path. Preserve source strings, code, whitespace and nested references according to the payload's owning reader/writer.

The shared XML writer writes carriage returns in element text as `&#13;` so filenames, display names and SoundObject payload text survive XML line-ending normalization.

Scene and clip renames reject characters forbidden in XML 1.0 before changing the project. Valid display-name characters, including tabs and ampersands, round-trip through normal XML escaping. [XML 1.0 character ranges](https://www.w3.org/TR/xml/#charsets)

A minimal extension with an explicit Stop can be added to a project containing the referenced group and Track.

```xml
<clips version="1">
  <scene id="verse" name="Verse" color="#536e91">
    <stop groupId="rhythm" trackId="drums"/>
  </scene>
</clips>
```

## Reading and recovery

1. On the raw project tree, permit the new singleton and run existing project structural migrations. Then validate the canonical tree. Legacy projects open with zero scenes, one-bar quantization and Trigger from Start. For an existing Clips section, apply each missing launch setting's default independently. Never infer a scene from Score or LiveData.
2. Load the project library through its existing shared object-reference map and construct Score normally. Defer resolving Clips until both are complete, even if Clips appears first in XML. Load payloads through their owning SoundObject/AudioClip readers. Only class-local historical forms already supported by those readers apply.
3. Validate the full scene graph before project activation. A cell's group ID must identify exactly one root Track group before resolving its Track ID. Reject future/malformed versions, duplicate singleton, unknown elements/attributes/meaningful text in Clips structural elements, missing required values, malformed color/mode, duplicate scene/clip IDs, duplicate cells, missing/ambiguous group and Track IDs, incompatible or multiple payloads, invalid duration/start, and unresolved or cyclic library references. Face a non-Track score group or unknown clip type with the same diagnostic policy. Whitespace-only formatting between structural children is allowed.
4. Return an error with resource, element path, offending field/value, reason and recovery. Keep the previously active document, sources, dirty state and history intact. Do not auto-repair a meaningful orphan or unknown type. A missing audio file on disk is an offline resource condition, separate from an invalid stored path or reference.
5. Use one `ObjRefSaveMap` for the project, and a fresh owned XML tree for each write. A current or second round trip preserves relationships and stable IDs. On a project without scenes, verify unchanged canonical output against existing fixtures. Project load, Save As and full project copy preserve the established semantics of file references. Resolve and relocate nonblank file references using their exact spelling, including spaces in filenames. Standalone resource, disk, library and BlueShare roots gain no Clips wrapper.

## Reader compatibility

The extension has its own version. It requires no legacy version rewrite or data migration. Blue 3.0's strict reader can reject the extra section. Earlier Java can ignore it and discard it on save. Explain the Clips-aware editing requirement in the manual and first-authoring help. A read-only visit to Clips on an older project adds no section.
