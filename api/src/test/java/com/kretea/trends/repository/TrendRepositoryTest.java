package com.kretea.trends.repository;

import com.kretea.trends.model.Trend;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.autoconfigure.orm.jpa.DataJpaTest;
import org.springframework.data.domain.Page;
import org.springframework.test.context.ActiveProfiles;
import org.springframework.data.domain.PageRequest;
import org.springframework.data.domain.Sort;

import java.util.List;

import static org.assertj.core.api.Assertions.assertThat;

@ActiveProfiles("test")
@DataJpaTest(properties = {
        "spring.jpa.hibernate.ddl-auto=create-drop",
        "spring.jpa.properties.hibernate.dialect=org.hibernate.dialect.H2Dialect"
})
class TrendRepositoryTest {

    @Autowired
    TrendRepository repo;

    private void save(String url, String... tags) {
        repo.save(Trend.builder().sourceUrl(url).imageUrl(url + ".png")
                .styleTags(List.of(tags)).primaryColors(List.of()).build());
    }

    @BeforeEach
    void seed() {
        save("https://a.com", "Neo-Brutalism", "Brutalist", "Bold");
        save("https://b.com", "Minimal");
        save("https://c.com", "100%_Pure");
        save("https://e.com", "Bored Panda", "Dark-Red", "Red Accent");
    }

    private Page<Trend> search(String tag, int size) {
        return repo.searchByTag(tag, PageRequest.of(0, size, Sort.by("createdAt").descending()));
    }

    @Test
    void caseInsensitiveWordPrefixMatch() {
        assertThat(search("brutal", 10).getContent()).extracting(Trend::getSourceUrl).containsExactly("https://a.com");
        assertThat(search("MINI", 10).getTotalElements()).isEqualTo(1);
    }

    @Test
    void multipleMatchingTagsDoNotDuplicate() {
        // "Neo-Brutalism" and "Brutalist" both match "brutal"
        Page<Trend> page = search("brutal", 10);
        assertThat(page.getContent()).hasSize(1);
        assertThat(page.getTotalElements()).isEqualTo(1);
    }

    @Test
    void likeWildcardsAreEscaped() {
        assertThat(search("100%", 10).getContent()).extracting(Trend::getSourceUrl).containsExactly("https://c.com");
        assertThat(search("100%_", 10).getTotalElements()).isEqualTo(1);
        assertThat(search("%", 10).getTotalElements()).isZero();
        assertThat(search("_", 10).getTotalElements()).isZero();
        assertThat(search("1_0", 10).getTotalElements()).isZero();
        assertThat(search("zzz", 10).getTotalElements()).isZero();
    }

    @Test
    void matchesWordStartsOnlyNotSubstrings() {
        // "red" must not match "Bored"; it matches "Dark-Red" and "Red Accent" (same trend, counted once)
        assertThat(search("red", 10).getContent()).extracting(Trend::getSourceUrl).containsExactly("https://e.com");
        assertThat(search("accent", 10).getTotalElements()).isEqualTo(1);
        assertThat(search("ore", 10).getTotalElements()).isZero();
        assertThat(search("brutalism", 10).getTotalElements()).isEqualTo(1);
        assertThat(search("rutal", 10).getTotalElements()).isZero();
    }

    @Test
    void countAndPaginationAreConsistent() {
        save("https://d.com", "Brutal", "Brutalist");
        Page<Trend> first = repo.searchByTag("brutal", PageRequest.of(0, 1, Sort.by("createdAt").descending()));
        assertThat(first.getTotalElements()).isEqualTo(2);
        assertThat(first.getTotalPages()).isEqualTo(2);
    }
}
