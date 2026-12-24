/// Interface languages with a complete catalog.
const supportedLanguages = ['en', 'id'];

/// Picks the interface language: the person's override, else the first device
/// preference we can serve, else English. See docs/localization.md.
///
/// A device preference is used again as soon as the override is null. This is
/// only the interface language; reply and result languages are draft fields.
String resolveLocale(
  String? override,
  List<String> deviceTags,
  List<String> supported,
) {
  for (final tag in [?override, ...deviceTags]) {
    final wanted = _Tag.parse(tag);
    String? best;
    var bestScore = -1;
    for (final candidate in supported) {
      final have = _Tag.parse(candidate);
      // A script or region on the supported side is a promise about the text:
      // never serve Simplified for Traditional, or one region for another.
      if (have.language != wanted.language ||
          (have.script != null && have.script != wanted.script) ||
          (have.region != null && have.region != wanted.region)) {
        continue;
      }
      final score =
          (have.script == null ? 0 : 1) + (have.region == null ? 0 : 1);
      if (score > bestScore) {
        best = candidate;
        bestScore = score;
      }
    }
    if (best != null) return best;
  }
  return 'en';
}

class _Tag {
  const _Tag(this.language, this.script, this.region);

  factory _Tag.parse(String tag) {
    final parts = tag.split(RegExp('[-_]'));
    var language = parts.first.toLowerCase();
    if (language == 'in') language = 'id';
    String? script;
    String? region;
    for (final part in parts.skip(1)) {
      if (part.length == 4) {
        script = part[0].toUpperCase() + part.substring(1).toLowerCase();
      } else if (part.length == 2 || part.length == 3) {
        region = part.toUpperCase();
      }
    }
    if (language == 'zh') {
      script ??= const {'TW', 'HK', 'MO'}.contains(region) ? 'Hant' : 'Hans';
    }
    return _Tag(language, script, region);
  }

  final String language;
  final String? script;
  final String? region;
}
