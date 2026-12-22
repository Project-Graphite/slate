use super::catalog::Catalog;
use super::model::{Page, Spot, Tile, new_id};
use std::collections::{HashMap, HashSet};

const FLOW_CELL_WIDTH: f64 = 72.0;
const FLOW_CELL_HEIGHT: f64 = 76.0;
const SQUEEZED_CELL_WIDTH: f64 = 52.0;
const SQUEEZED_CELL_HEIGHT: f64 = 48.0;

pub struct Arrangement {
    pub columns: i64,
    pub rows: i64,
    pub tiles: Vec<Tile>,
}

fn cells(x: i64, y: i64, w: i64, h: i64) -> impl Iterator<Item = (i64, i64)> {
    (y..y + h).flat_map(move |row| (x..x + w).map(move |column| (column, row)))
}

fn placed(tile: &Tile, x: i64, y: i64, w: i64, h: i64) -> Tile {
    Tile {
        x,
        y,
        w,
        h,
        ..tile.clone()
    }
}

impl Page {
    pub fn columns_for(&self, width: f64, height: f64) -> i64 {
        let wide = width > height;
        let tall = self.columns < self.rows;
        if wide != tall
            && width / self.columns as f64 >= SQUEEZED_CELL_WIDTH
            && height / self.rows as f64 >= SQUEEZED_CELL_HEIGHT
        {
            return self.columns;
        }
        let most = match (wide, tall) {
            (false, false) => self.columns / 2,
            (true, true) => self.columns * 2,
            _ => self.columns,
        };
        ((width / FLOW_CELL_WIDTH) as i64).clamp(2, most.max(2))
    }

    pub fn row_height(&self, arranged: &Arrangement, height: f64, gap: f64) -> f64 {
        let own =
            arranged.columns == self.columns && height / self.rows as f64 >= SQUEEZED_CELL_HEIGHT;
        ((height + gap) / arranged.rows as f64).max(if own { 0.0 } else { FLOW_CELL_HEIGHT })
    }

    pub fn arrange(&self, columns: i64, catalog: &Catalog) -> Arrangement {
        if columns == self.columns {
            return Arrangement {
                columns,
                rows: self.rows,
                tiles: self.tiles.clone(),
            };
        }
        let mut set: Vec<Tile> = self
            .fitted
            .get(&columns.to_string())
            .into_iter()
            .flatten()
            .filter_map(|spot| {
                let tile = self.tiles.iter().find(|tile| tile.id == spot.id)?;
                Some(placed(tile, spot.x, spot.y, spot.w, spot.h))
            })
            .collect();
        let mut taken: HashSet<(i64, i64)> = set
            .iter()
            .flat_map(|tile| cells(tile.x, tile.y, tile.w, tile.h))
            .collect();
        let mut rest: Vec<&Tile> = self
            .tiles
            .iter()
            .filter(|tile| set.iter().all(|known| known.id != tile.id))
            .collect();
        rest.sort_by_key(|tile| (tile.y, tile.x));
        let mut flowed = Vec::new();
        for tile in rest {
            let w = if tile.w * 2 > columns {
                columns
            } else {
                tile.w.max(catalog.least(&tile.kind).0.min(columns))
            };
            let (x, y) = (0..)
                .find_map(|y| {
                    (0..=columns - w)
                        .find(|&x| cells(x, y, w, tile.h).all(|cell| !taken.contains(&cell)))
                        .map(|x| (x, y))
                })
                .expect("there is always a free row further down");
            taken.extend(cells(x, y, w, tile.h));
            flowed.push(placed(tile, x, y, w, tile.h));
        }
        let rows = set
            .iter()
            .chain(&flowed)
            .map(|tile| tile.y + tile.h)
            .max()
            .unwrap_or(0)
            .max(self.rows);
        if set.is_empty() {
            for tile in &mut flowed {
                for cell in cells(tile.x, tile.y, tile.w, tile.h) {
                    taken.remove(&cell);
                }
                let free = |w: i64, h: i64| {
                    tile.x + w <= columns
                        && tile.y + h <= rows
                        && cells(tile.x, tile.y, w, h).all(|cell| !taken.contains(&cell))
                };
                let mut w = tile.w;
                while free(w + 1, tile.h) {
                    w += 1;
                }
                let mut h = tile.h;
                while free(w, h + 1) {
                    h += 1;
                }
                (tile.w, tile.h) = (w, h);
                taken.extend(cells(tile.x, tile.y, w, h));
            }
        }
        set.append(&mut flowed);
        Arrangement {
            columns,
            rows,
            tiles: set,
        }
    }

    pub fn fit(&self, columns: i64, catalog: &Catalog) -> Page {
        if columns == self.columns {
            return self.clone();
        }
        let arranged = self.arrange(columns, catalog);
        Page {
            tiles: arranged.tiles,
            columns: arranged.columns,
            rows: arranged.rows,
            fitted: Default::default(),
            ..self.clone()
        }
    }

    pub fn keep(&self, edited: Page) -> Page {
        if edited.columns == self.columns {
            return edited;
        }
        let mut page = self.clone();
        page.tiles
            .retain(|tile| edited.tiles.iter().any(|known| known.id == tile.id));
        page.fitted.insert(
            edited.columns.to_string(),
            edited
                .tiles
                .iter()
                .map(|tile| Spot {
                    id: tile.id.clone(),
                    x: tile.x,
                    y: tile.y,
                    w: tile.w,
                    h: tile.h,
                    rest: Default::default(),
                })
                .collect(),
        );
        page
    }

    pub fn duplicate(&self, name: String) -> Page {
        let ids: HashMap<&str, String> = self
            .tiles
            .iter()
            .map(|tile| (tile.id.as_str(), new_id()))
            .collect();
        let mut page = self.clone();
        page.id = new_id();
        page.name = name;
        page.tiles = self
            .tiles
            .iter()
            .map(|tile| Tile {
                id: ids[tile.id.as_str()].clone(),
                ..tile.renewed()
            })
            .collect();
        for spots in page.fitted.values_mut() {
            spots.retain_mut(|spot| {
                ids.get(spot.id.as_str()).is_some_and(|id| {
                    spot.id.clone_from(id);
                    true
                })
            });
        }
        page
    }

    pub fn accepts(&self, tile: &Tile, catalog: &Catalog) -> bool {
        let (width, height) = catalog.least(&tile.kind);
        tile.x >= 0
            && tile.y >= 0
            && tile.w >= width.min(self.columns)
            && tile.h >= height.min(self.rows)
            && tile.x + tile.w <= self.columns
            && tile.y + tile.h <= self.rows
            && self.tiles.iter().all(|other| !tile.overlaps(other))
    }

    pub fn sized(&self, columns: i64, rows: i64, catalog: &Catalog) -> Option<Page> {
        let next = Page {
            columns,
            rows,
            ..self.clone()
        };
        next.tiles
            .iter()
            .all(|tile| next.accepts(tile, catalog))
            .then_some(next)
    }

    pub fn with(&self, tile: Tile) -> Page {
        let mut page = self.clone();
        page.tiles.retain(|known| known.id != tile.id);
        page.tiles.push(tile);
        page
    }

    pub fn moved(&self, tile: &Tile, x: i64, y: i64, catalog: &Catalog) -> Option<Page> {
        let moved = placed(tile, x, y, tile.w, tile.h);
        let mut changed: Vec<Tile> = self
            .tiles
            .iter()
            .filter(|other| moved.overlaps(other))
            .map(|other| {
                placed(
                    other,
                    other.x + tile.x - x,
                    other.y + tile.y - y,
                    other.w,
                    other.h,
                )
            })
            .collect();
        changed.push(moved);
        let next = changed
            .iter()
            .fold(self.clone(), |page, tile| page.with(tile.clone()));
        changed
            .iter()
            .all(|tile| next.accepts(tile, catalog))
            .then_some(next)
    }

    pub fn room_for(&self, kind: &str, catalog: &Catalog) -> Option<Tile> {
        let found = catalog.kind(kind)?;
        let least = (
            found.min_width.min(self.columns),
            found.min_height.min(self.rows),
        );
        let (mut w, mut h) = (found.width.min(self.columns), found.height.min(self.rows));
        loop {
            let tile = catalog.tile(kind, 0, 0);
            let room = (0..=self.rows - h)
                .flat_map(|y| (0..=self.columns - w).map(move |x| (x, y)))
                .map(|(x, y)| placed(&tile, x, y, w, h))
                .find(|tile| self.accepts(tile, catalog));
            if room.is_some() || (w, h) == least {
                return room;
            }
            (w, h) = ((w - 1).max(least.0), (h - 1).max(least.1));
        }
    }
}
