SELECT
  toStartOfInterval(timestamp, INTERVAL '1' DAY) AS day,
  blob2 AS build,
  SUM(_sample_interval) AS downloads
FROM origami_downloads
WHERE index1 = 'Origami.dmg' AND blob1 = 'GET' AND timestamp > NOW() - INTERVAL '90' DAY
GROUP BY day, build
ORDER BY day
FORMAT TabSeparated
