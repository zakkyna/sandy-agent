import 'package:sandy/catalog.dart';

/// Fictional choices of a bakery.
const bakery = [
  CatalogItem(
    'skill',
    'skill-menu',
    {'en': 'Menu layout', 'id': 'Tata letak menu'},
    version: '2',
    source: 'Bakery kit',
    recent: 2,
  ),
  CatalogItem('skill', 'skill-menu-old', {
    'en': 'Menu layout',
    'id': 'Tata letak menu',
  }, source: 'My skills'),
  CatalogItem(
    'skill',
    'skill-stock',
    {'en': 'Stock count', 'id': 'Hitung stok'},
    aliases: ['inventaris gudang'],
  ),
  CatalogItem('result', 'menu-friday', {
    'en': 'Menu Friday.pdf',
    'id': 'Menu Jumat.pdf',
  }, source: 'Library'),
  CatalogItem('project', 'p-shop', {'en': 'Menu board', 'id': 'Papan menu'}),
  CatalogItem('conversation', 'c-supplier', {
    'en': 'Supplier menu talk',
    'id': 'Obrolan pemasok menu',
  }),
  CatalogItem('app', 'a-sheets', {'en': 'Sheets', 'id': 'Sheets'}),
  CatalogItem('tool', 'calc', {'en': 'Calculator', 'id': 'Kalkulator'}),
];

const bakerySnapshot = CatalogSnapshot(
  items: bakery,
  actions: {'create', 'search', 'analyze', 'review', 'skills'},
);
