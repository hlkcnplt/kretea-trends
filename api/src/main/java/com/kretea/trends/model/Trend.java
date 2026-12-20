package com.kretea.trends.model;

import jakarta.persistence.*;
import lombok.AllArgsConstructor;
import lombok.Builder;
import lombok.Data;
import lombok.NoArgsConstructor;
import org.hibernate.annotations.BatchSize;
import org.hibernate.annotations.CreationTimestamp;

import java.time.LocalDateTime;
import java.util.List;
import java.util.UUID;

@Entity
// Feed and search pages are ordered by creation time, newest first.
@Table(name = "trends", indexes = @Index(name = "idx_trends_created_at", columnList = "created_at"))
@Data
@Builder
@NoArgsConstructor
@AllArgsConstructor
public class Trend {

    @Id
    @GeneratedValue(strategy = GenerationType.UUID)
    private UUID id;

    @Column(nullable = false, unique = true, length = 1000)
    private String sourceUrl;

    @Column(nullable = false, length = 1000)
    private String imageUrl;

    @Column(length = 500)
    private String title;

    @ElementCollection
    @BatchSize(size = 50)
    @CollectionTable(
        name = "trend_style_tags",
        joinColumns = @JoinColumn(name = "trend_id"),
        indexes = {
            @Index(name = "idx_trend_style_tags_trend_id", columnList = "trend_id")
        }
    )
    @Column(name = "style_tag")
    private List<String> styleTags;

    @ElementCollection
    @BatchSize(size = 50)
    @CollectionTable(
        name = "trend_primary_colors",
        joinColumns = @JoinColumn(name = "trend_id"),
        indexes = {
            @Index(name = "idx_trend_primary_colors_trend_id", columnList = "trend_id")
        }
    )
    @Column(name = "primary_color")
    private List<String> primaryColors;

    @CreationTimestamp
    private LocalDateTime createdAt;
}
