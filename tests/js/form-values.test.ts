import { describe, expect, it } from 'vitest'
import { hasId, noerdLinkHref, normalizeId, withoutId } from '../../resources/js/composables/form-values'

describe('noerdLinkHref', () => {
    it('completes bare hosts and keeps everything else', () => {
        expect(noerdLinkHref('example.com')).toBe('https://example.com')
        expect(noerdLinkHref('  www.example.com/a?b=1 ')).toBe('https://www.example.com/a?b=1')
        expect(noerdLinkHref('http://example.com')).toBe('http://example.com')
        expect(noerdLinkHref('https://example.com')).toBe('https://example.com')
        expect(noerdLinkHref('/imprint')).toBe('/imprint')
        expect(noerdLinkHref('#top')).toBe('#top')
        expect(noerdLinkHref('mailto:a@example.com')).toBe('mailto:a@example.com')
        expect(noerdLinkHref('tel:+49301234')).toBe('tel:+49301234')
        expect(noerdLinkHref('//cdn.example.com/x')).toBe('https://cdn.example.com/x')
        expect(noerdLinkHref('')).toBe('')
    })
})

describe('ids', () => {
    const uuid = '9f3a1c2e-0000-4000-8000-000000000001'
    const ulid = '01HX7Z8Y6V5T4S3R2Q1P0N9M8K'

    it('compares ids as strings', () => {
        expect(hasId([1, 2], '2')).toBe(true)
        expect(hasId([uuid], uuid)).toBe(true)
        expect(hasId([9], uuid)).toBe(false)
        expect(hasId([1], ulid)).toBe(false)
        expect(hasId(null, 1)).toBe(false)
    })

    it('removes and normalizes ids', () => {
        expect(withoutId([uuid, ulid], uuid)).toEqual([ulid])
        expect(withoutId([1, 2, 3], '2')).toEqual([1, 3])
        expect(normalizeId('42')).toBe(42)
        expect(normalizeId(uuid)).toBe(uuid)
        expect(normalizeId(ulid)).toBe(ulid)
    })
})
