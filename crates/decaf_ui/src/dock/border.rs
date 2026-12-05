//! Borders: each maximal run of panel edges along one line, which drags as one
//! so the panels on either side stay flush. Edges that meet end to end join
//! into one border, so a border snapped onto another merges with it.

use super::layout::{Area, EPS, Rect, Tile};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
	/// A vertical border lies on an x line and is dragged sideways.
	pub vertical: bool,
	/// The line it lies on, as a fraction of the area.
	pub line: f32,
	/// Where it starts and ends along the line.
	pub start: f32,
	pub end: f32,
}

/// A panel edge on a line: the panel, and where the edge runs along the line.
struct Edge {
	tile: usize,
	start: f32,
	end: f32,
}

/// (position, size) across a line, and (position, size) along it.
fn axes(r: Rect, vertical: bool) -> ((f32, f32), (f32, f32)) {
	if vertical {
		((r.x, r.width), (r.y, r.height))
	} else {
		((r.y, r.height), (r.x, r.width))
	}
}

fn same(a: f32, b: f32) -> bool {
	(a - b).abs() < EPS
}

/// The docked panel edges on `line`, sorted along it.
fn edges(tiles: &[Tile], vertical: bool, line: f32) -> Vec<Edge> {
	let mut edges: Vec<Edge> = (0..tiles.len())
		.filter(|&i| !tiles[i].floating)
		.filter_map(|i| {
			let ((pos, size), (start, len)) = axes(tiles[i].rect, vertical);
			(same(pos, line) || same(pos + size, line)).then_some(Edge {
				tile: i,
				start,
				end: start + len,
			})
		})
		.collect();
	edges.sort_by(|a, b| a.start.total_cmp(&b.start));
	edges
}

impl Area {
	/// Every border between or beside docked panels. The area's own outline is
	/// not a border, since nothing lies past it.
	pub fn borders(self, tiles: &[Tile]) -> Vec<Border> {
		let mut lines: Vec<(bool, f32)> = tiles
			.iter()
			.filter(|t| !t.floating)
			.flat_map(|t| {
				[true, false].into_iter().flat_map(move |vertical| {
					let ((pos, size), _) = axes(t.rect, vertical);
					[(vertical, pos), (vertical, pos + size)]
				})
			})
			.filter(|&(_, line)| line > EPS && line < 1.0 - EPS)
			.collect();
		lines.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
		lines.dedup_by(|a, b| a.0 == b.0 && same(a.1, b.1));

		let mut borders: Vec<Border> = Vec::new();
		for (vertical, line) in lines {
			for edge in edges(tiles, vertical, line) {
				match borders.last_mut() {
					Some(b)
						if b.vertical == vertical
							&& same(b.line, line) && edge.start <= b.end + EPS =>
					{
						b.end = b.end.max(edge.end);
					}
					_ => borders.push(Border {
						vertical,
						line,
						start: edge.start,
						end: edge.end,
					}),
				}
			}
		}
		borders
	}

	/// The panels a drag of `border` moves, and the stretch of it they span.
	/// With `at` (a point along the line), only the stretch around it where
	/// edges overlap, to split a border back into pieces.
	pub fn border_members(
		self,
		tiles: &[Tile],
		border: Border,
		at: Option<f32>,
	) -> (Vec<usize>, Border) {
		let edges: Vec<Edge> = edges(tiles, border.vertical, border.line)
			.into_iter()
			.filter(|e| e.start >= border.start - EPS && e.end <= border.end + EPS)
			.collect();
		let Some(at) = at else {
			return (edges.iter().map(|e| e.tile).collect(), border);
		};
		let Some(seed) = edges.iter().find(|e| e.start <= at && at < e.end) else {
			return (Vec::new(), border);
		};
		let (mut lo, mut hi) = (seed.start, seed.end);
		let mut members = vec![seed.tile];
		// Grow while another edge overlaps the stretch (touching is not enough).
		loop {
			let before = members.len();
			for e in &edges {
				if !members.contains(&e.tile) && e.start < hi - EPS && lo < e.end - EPS {
					members.push(e.tile);
					lo = lo.min(e.start);
					hi = hi.max(e.end);
				}
			}
			if members.len() == before {
				return (
					members,
					Border {
						start: lo,
						end: hi,
						..border
					},
				);
			}
		}
	}

	/// Moves the edges of `members` that lie on `border` to `line`.
	pub fn move_border(
		self,
		tiles: &[Tile],
		members: &[usize],
		border: Border,
		line: f32,
	) -> Option<Vec<Tile>> {
		let mut next = tiles.to_vec();
		for &i in members {
			let r = &mut next.get_mut(i)?.rect;
			let (pos, size) = if border.vertical {
				(&mut r.x, &mut r.width)
			} else {
				(&mut r.y, &mut r.height)
			};
			if same(*pos, border.line) {
				*size += *pos - line;
				*pos = line;
			} else {
				*size = line - *pos;
			}
		}
		self.valid(next)
	}
}

/// Where a border dragged to `pos` lands: on the line of another parallel
/// border within `reach`, so borders snap together, or else right at `pos`.
pub fn snap_line(borders: &[Border], dragged: Border, pos: f32, reach: f32) -> f32 {
	borders
		.iter()
		.filter(|b| b.vertical == dragged.vertical && !same(b.line, dragged.line))
		.map(|b| b.line)
		.filter(|&line| (line - pos).abs() <= reach)
		.min_by(|a, b| (a - pos).abs().total_cmp(&(b - pos).abs()))
		.unwrap_or(pos)
}

#[cfg(test)]
mod tests {
	use super::super::layout::tests::AREA;
	use super::*;

	// Top row split at x 0.5, bottom row split at x 0.25.
	fn tiles() -> Vec<Tile> {
		super::super::layout::tests::tiles(&[
			(0.0, 0.0, 0.5, 0.5),
			(0.5, 0.0, 0.5, 0.5),
			(0.0, 0.5, 0.25, 0.5),
			(0.25, 0.5, 0.75, 0.5),
		])
	}

	#[test]
	fn borders_join_edges_that_meet_end_to_end() {
		let borders = AREA.borders(&tiles());
		let across: Vec<_> = borders.iter().filter(|b| !b.vertical).collect();
		assert_eq!(
			across,
			[&Border {
				vertical: false,
				line: 0.5,
				start: 0.0,
				end: 1.0
			}]
		);
		assert_eq!(borders.iter().filter(|b| b.vertical).count(), 2);
	}

	#[test]
	fn dragging_a_border_moves_every_panel_on_it_freely() {
		let tiles = tiles();
		let border = Border {
			vertical: true,
			line: 0.5,
			start: 0.0,
			end: 0.5,
		};
		let (members, stretch) = AREA.border_members(&tiles, border, None);
		assert_eq!(stretch, border);
		let next = AREA.move_border(&tiles, &members, border, 0.63).unwrap();
		assert_eq!((next[0].rect.width, next[1].rect.x), (0.63, 0.63));
		assert_eq!(&next[2..], &tiles[2..]);
		// Squashing a panel below the minimum is refused.
		assert!(AREA.move_border(&tiles, &members, border, 0.95).is_none());
	}

	#[test]
	fn snapped_borders_merge_and_can_split_again() {
		let tiles = tiles();
		let top = Border {
			vertical: true,
			line: 0.5,
			start: 0.0,
			end: 0.5,
		};
		let bottom = Border {
			vertical: true,
			line: 0.25,
			start: 0.5,
			end: 1.0,
		};
		// Near the bottom border's line, the top one snaps onto it; further off it stays put.
		assert_eq!(snap_line(&[top, bottom], top, 0.27, 0.03), 0.25);
		assert_eq!(snap_line(&[top, bottom], top, 0.3, 0.03), 0.3);
		let merged = AREA.move_border(&tiles, &[0, 1], top, 0.25).unwrap();
		let line = Border {
			vertical: true,
			line: 0.25,
			start: 0.0,
			end: 1.0,
		};
		assert!(AREA.borders(&merged).contains(&line));
		assert_eq!(AREA.border_members(&merged, line, None).0.len(), 4);
		// Dragging from one stretch only takes the panels overlapping it.
		let (mut top_only, stretch) = AREA.border_members(&merged, line, Some(0.1));
		top_only.sort();
		assert_eq!(top_only, [0, 1]);
		// Only that stretch shows as dragged.
		assert_eq!((stretch.start, stretch.end), (0.0, 0.5));
	}

	#[test]
	fn a_border_moves_every_tab_of_a_group() {
		// Two tabs on the left, one panel on the right.
		let mut tabs = super::super::layout::tests::tiles(&[
			(0.0, 0.0, 0.5, 1.0),
			(0.0, 0.0, 0.5, 1.0),
			(0.5, 0.0, 0.5, 1.0),
		]);
		tabs[1].group = 0;
		let borders = AREA.borders(&tabs);
		assert_eq!(
			borders,
			[Border {
				vertical: true,
				line: 0.5,
				start: 0.0,
				end: 1.0
			}]
		);
		let (members, _) = AREA.border_members(&tabs, borders[0], None);
		let next = AREA.move_border(&tabs, &members, borders[0], 0.6).unwrap();
		assert_eq!(
			(next[0].rect.width, next[1].rect.width, next[2].rect.x),
			(0.6, 0.6, 0.6)
		);
	}
}
