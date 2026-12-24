import 'package:sandy/fixtures.dart';
import 'package:sandy/ports.dart';

/// The 12-item mixed batch of docs/chat-composer.md, all fictional.
const batch = [
  IncomingFile('prices.xlsx', 18432, '/kitchen/prices.xlsx'),
  IncomingFile('prices.xlsx', 20480, '/archive/prices.xlsx'),
  IncomingFile('NOTES', 912, '/kitchen/NOTES'),
  IncomingFile('oven.bin', 4096, '/kitchen/oven.bin'),
  IncomingFile('market-day.mp4', 2147483648, '/phone/market-day.mp4'),
  IncomingFile('invoice.pdf', 88213, '/mail/invoice.pdf'),
  IncomingFile('old-books.zip', 1048576, '/backup/old-books.zip'),
  IncomingFile('orders.xlsm', 30720, '/kitchen/orders.xlsm'),
  IncomingFile('season.pptx', 512000, '/kitchen/season.pptx'),
  IncomingFile('price-tag.jpg', 245760, '/phone/price-tag.jpg', kind: 'image'),
  IncomingFile('voice-note.m4a', 64000, '/phone/voice-note.m4a'),
  IncomingFile('totals.py', 1300, '/kitchen/totals.py'),
];

const batchOutcomes = {
  'NOTES': FixtureOutcome.readable(),
  'oven.bin': FixtureOutcome.readable('noReader'),
  'market-day.mp4': FixtureOutcome.failed('tooLarge'),
  'invoice.pdf': FixtureOutcome.failed('damaged'),
  'old-books.zip': FixtureOutcome.failed('locked'),
  'orders.xlsm': FixtureOutcome.available(),
  'season.pptx': FixtureOutcome.readable('textOnly'),
  'price-tag.jpg': FixtureOutcome.readable(),
  'voice-note.m4a': FixtureOutcome.stuck(),
  'totals.py': FixtureOutcome.failed('interrupted'),
};
