use crate::app_state::canvas::canvas_pos::CanvasPos;
use crate::app_state::canvas::layer::{Layer, TILE_SIZE, TILE_SIZE_SIGNED, TileCoord};
use crate::utils::dimensions::DimensionsPxNonzero;
use std::collections::HashMap;
use std::ops::Deref;
use tiny_skia::{Color, Pixmap};

const BYTES_PER_PIXEL: usize = 4;
const PIXELS_PER_TILE: usize = (TILE_SIZE * TILE_SIZE) as usize;

const BITS_PER_BITSET_WORD: usize = 64;
const BITSET_WORDS_PER_TILE: usize = PIXELS_PER_TILE.div_ceil(BITS_PER_BITSET_WORD);

pub struct FloodScanner<'layer> {
    reader: LayerReader<'layer>,
    visited: VisitedPixels,
    target: PixmapPx,
    tolerance: u8,
    canvas_dimensions: DimensionsPxNonzero,
}

impl<'layer> FloodScanner<'layer> {
    pub fn scan(
        layer: &'layer Layer,
        start_pixel: CanvasPos,
        tolerance: u8,
        canvas_size: DimensionsPxNonzero,
    ) -> Vec<HorizontalRun> {
        let mut reader = LayerReader {
            layer,
            default_pixel: PixmapPx::from_tiny_skia_color(layer.default_color),
            cached_tile: None,
        };
        let target = reader.read_pixel(start_pixel);
        let scanner = Self {
            reader,
            visited: VisitedPixels::new(),
            target,
            tolerance,
            canvas_dimensions: canvas_size,
        };

        scanner.find_runs(start_pixel)
    }

    fn find_runs(mut self, start_pixel: CanvasPos) -> Vec<HorizontalRun> {
        let mut runs = Vec::new();

        if start_pixel.x < 0
            || start_pixel.x >= self.canvas_dimensions.width().cast_signed()
            || start_pixel.y < 0
            || start_pixel.y >= self.canvas_dimensions.height().cast_signed()
        {
            return runs;
        }

        let mut pending_start_pixels = vec![start_pixel];

        while let Some(start_pixel) = pending_start_pixels.pop() {
            // Make sure the pixel wasn't claimed by another run since it was queued.
            if !self.is_fillable(start_pixel) {
                continue;
            }

            let run = self.expand_run(start_pixel);
            self.queue_start_pixels_on_adjacent_rows(&run, &mut pending_start_pixels);
            self.visited.insert_run(&run);
            runs.push(run);
        }

        runs
    }

    /// True if the pixel's color is within tolerance of the target color and the pixel
    /// hasn't already been "filled" (visited).
    fn is_fillable(&mut self, pixel: CanvasPos) -> bool {
        !self.visited.contains(pixel)
            && self
                .reader
                .read_pixel(pixel)
                .is_within_tolerance_of(self.target, self.tolerance)
    }

    /// Grows left and right from a known-fillable pixel as far as the region allows.
    fn expand_run(&mut self, start_pixel: CanvasPos) -> HorizontalRun {
        let mut first_x = start_pixel.x;
        while first_x > 0
            && self.is_fillable(CanvasPos {
                x: first_x - 1,
                y: start_pixel.y,
            })
        {
            first_x -= 1;
        }

        let mut last_x = start_pixel.x;
        while last_x + 1 < self.canvas_dimensions.width().cast_signed()
            && self.is_fillable(CanvasPos {
                x: last_x + 1,
                y: start_pixel.y,
            })
        {
            last_x += 1;
        }

        HorizontalRun {
            canvas_y: start_pixel.y,
            first_x,
            last_x,
        }
    }

    /// Queues one start pixel per contiguous fillable stretch on the rows above and below the run.
    fn queue_start_pixels_on_adjacent_rows(
        &mut self,
        run: &HorizontalRun,
        pending_start_positions: &mut Vec<CanvasPos>,
    ) {
        for adjacent_y in [run.canvas_y - 1, run.canvas_y + 1] {
            if adjacent_y < 0 || adjacent_y > self.canvas_dimensions.height().cast_signed() {
                continue;
            }

            let mut previous_was_fillable = false;
            for canvas_x in run.first_x..=run.last_x {
                let current_pos = CanvasPos {
                    x: canvas_x,
                    y: adjacent_y,
                };

                let current_is_fillable = self.is_fillable(current_pos);
                if current_is_fillable && !previous_was_fillable {
                    pending_start_positions.push(current_pos);
                }
                previous_was_fillable = current_is_fillable;
            }
        }
    }
}

/// Handles reading pixels from the layer.
///
/// Caches the most recent tile to avoid re-hashing on every pixel.
struct LayerReader<'layer> {
    layer: &'layer Layer,
    /// The color that pixels in missing tiles read as.
    default_pixel: PixmapPx,
    cached_tile: Option<(TileCoord, Option<&'layer Pixmap>)>,
}

impl LayerReader<'_> {
    fn read_pixel(&mut self, canvas_pos: CanvasPos) -> PixmapPx {
        let location = PixelLocation::from_canvas_pos(canvas_pos);

        let tile = match self.cached_tile {
            Some((cached_coord, cached_tile)) if cached_coord == location.tile_coord => cached_tile,
            _ => {
                let tile = self.layer.get_tile_if_exists(location.tile_coord);
                self.cached_tile = Some((location.tile_coord, tile));
                tile
            }
        };

        match tile {
            Some(pixmap) => {
                let byte_start = location.index_in_tile * BYTES_PER_PIXEL;
                let data = pixmap.data();
                PixmapPx([
                    data[byte_start],
                    data[byte_start + 1],
                    data[byte_start + 2],
                    data[byte_start + 3],
                ])
            }
            None => self.default_pixel,
        }
    }
}

/// Tracks which pixels have been visited using bitsets, with one bitset per tile and one bit
/// for every pixel.
///
/// Bitsets are allocated per tile on demand.
struct VisitedPixels {
    bitset_index_by_tile: HashMap<TileCoord, usize>,
    bitsets: Vec<[u64; BITSET_WORDS_PER_TILE]>,
    cached_bitset_index_lookup: Option<(TileCoord, usize)>,
}

impl VisitedPixels {
    fn new() -> Self {
        Self {
            bitset_index_by_tile: HashMap::new(),
            bitsets: Vec::new(),
            cached_bitset_index_lookup: None,
        }
    }

    fn bitset_index(&mut self, tile_coord: TileCoord, create_if_missing: bool) -> Option<usize> {
        if let Some((cached_tile_coord, cached_bitset_index)) = self.cached_bitset_index_lookup
            && cached_tile_coord == tile_coord
        {
            return Some(cached_bitset_index);
        }

        let index = match self.bitset_index_by_tile.get(&tile_coord) {
            Some(&existing_index) => existing_index,
            None if create_if_missing => {
                let new_index = self.bitsets.len();
                self.bitsets.push([0; BITSET_WORDS_PER_TILE]);
                self.bitset_index_by_tile.insert(tile_coord, new_index);
                new_index
            }
            None => return None,
        };

        self.cached_bitset_index_lookup = Some((tile_coord, index));
        Some(index)
    }

    fn contains(&mut self, pixel: CanvasPos) -> bool {
        let location = PixelLocation::from_canvas_pos(pixel);
        let Some(bitset_index) = self.bitset_index(location.tile_coord, false) else {
            return false;
        };
        let word = location.index_in_tile / BITS_PER_BITSET_WORD;
        let bit = location.index_in_tile % BITS_PER_BITSET_WORD;
        self.bitsets[bitset_index][word] & (1u64 << bit) != 0
    }

    fn insert(&mut self, canvas_pos: CanvasPos) {
        let location = PixelLocation::from_canvas_pos(canvas_pos);
        let bitset_index = self
            .bitset_index(location.tile_coord, true)
            .expect("bitset should be created on demand");
        let word = location.index_in_tile / BITS_PER_BITSET_WORD;
        let bit = location.index_in_tile % BITS_PER_BITSET_WORD;
        self.bitsets[bitset_index][word] |= 1u64 << bit;
    }

    fn insert_run(&mut self, run: &HorizontalRun) {
        for canvas_x in run.first_x..=run.last_x {
            self.insert(CanvasPos {
                x: canvas_x,
                y: run.canvas_y,
            });
        }
    }
}

/// Premultiplied RGBA8, the same layout the pixmaps store.
#[derive(Clone, Copy)]
pub struct PixmapPx([u8; BYTES_PER_PIXEL]);

impl PixmapPx {
    pub fn from_tiny_skia_color(color: Color) -> PixmapPx {
        let premultiplied = color.premultiply().to_color_u8();
        Self([
            premultiplied.red(),
            premultiplied.green(),
            premultiplied.blue(),
            premultiplied.alpha(),
        ])
    }

    fn is_within_tolerance_of(self, target: PixmapPx, tolerance: u8) -> bool {
        self.iter()
            .zip(target.iter())
            .all(|(&self_channel, &target_channel)| {
                self_channel.abs_diff(target_channel) <= tolerance
            })
    }
}

impl Deref for PixmapPx {
    type Target = [u8; BYTES_PER_PIXEL];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

pub struct PixelLocation {
    pub tile_coord: TileCoord,
    /// Pixel index (not byte index) within the tile, row-major.
    pub index_in_tile: usize,
}

impl PixelLocation {
    pub fn from_canvas_pos(canvas_pos: CanvasPos) -> PixelLocation {
        let x_in_tile = canvas_pos.x.rem_euclid(TILE_SIZE_SIGNED) as usize;
        let y_in_tile = canvas_pos.y.rem_euclid(TILE_SIZE_SIGNED) as usize;
        PixelLocation {
            tile_coord: TileCoord::from_canvas_coords(canvas_pos.x, canvas_pos.y),
            index_in_tile: y_in_tile * TILE_SIZE as usize + x_in_tile,
        }
    }
}

/// A horizontal run of pixels on one canvas row. Both ends are inclusive.
pub struct HorizontalRun {
    pub canvas_y: i32,
    pub first_x: i32,
    pub last_x: i32,
}
