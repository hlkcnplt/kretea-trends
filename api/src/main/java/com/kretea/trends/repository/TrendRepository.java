package com.kretea.trends.repository;

import com.kretea.trends.model.Trend;
import org.springframework.data.domain.Page;
import org.springframework.data.domain.Pageable;
import org.springframework.data.jpa.repository.JpaRepository;
import org.springframework.data.jpa.repository.Query;
import org.springframework.data.repository.query.Param;
import org.springframework.stereotype.Repository;

import java.util.UUID;

@Repository
public interface TrendRepository extends JpaRepository<Trend, UUID> {

    boolean existsBySourceUrl(String sourceUrl);

    /**
     * Case-insensitive word-prefix match on style tags: a tag matches when it, or one of its
     * space/hyphen-separated words, starts with the search term ("red" matches "Red" and
     * "Dark-Red" but not "Bored"). Patterns are lower-cased LIKE patterns with wildcards
     * escaped by '!' (see {@link #searchByTag}). EXISTS avoids duplicate rows (and wrong
     * counts) when several tags match.
     */
    @Query("""
            select t from Trend t
            where exists (
                select 1 from Trend x join x.styleTags s
                where x = t and (lower(s) like :prefix escape '!'
                    or lower(s) like :spacePrefix escape '!'
                    or lower(s) like :hyphenPrefix escape '!'))
            """)
    Page<Trend> findByStyleTagWordPrefix(@Param("prefix") String prefix,
                                         @Param("spacePrefix") String spacePrefix,
                                         @Param("hyphenPrefix") String hyphenPrefix,
                                         Pageable pageable);

    default Page<Trend> searchByTag(String tag, Pageable pageable) {
        String escaped = tag.trim().toLowerCase(java.util.Locale.ROOT)
                .replace("!", "!!").replace("%", "!%").replace("_", "!_");
        return findByStyleTagWordPrefix(escaped + "%", "% " + escaped + "%", "%-" + escaped + "%", pageable);
    }
}
