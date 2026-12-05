import { describe, expect, it } from 'vitest'
import { editableCurrency, formatCurrency, normalizeCurrencyValue, parseCurrency } from '../../resources/js/composables/currency'

// What the reader types must become the amount they meant — or be rejected, never guessed.
const de = (input: unknown) => parseCurrency(input, ',')
const en = (input: unknown) => parseCurrency(input, '.')
const ok = (value: number | null) => ({ valid: true, value })
const rejected = { valid: false, value: null }

describe('parseCurrency', () => {
    it('reads the locale notation', () => {
        expect(de('1.234,56')).toEqual(ok(1234.56))
        expect(de('12,5')).toEqual(ok(12.5))
        expect(en('1,234.56')).toEqual(ok(1234.56))
        expect(de('€ 1.234,56')).toEqual(ok(1234.56))
        expect(de('1 234,56')).toEqual(ok(1234.56))
        expect(de('1 234,56')).toEqual(ok(1234.56))
        expect(parseCurrency("1'234.56", '.')).toEqual(ok(1234.56))
    })

    it('reads the other notation decimal separator', () => {
        expect(de('12.50')).toEqual(ok(12.5))
        expect(de('12.5')).toEqual(ok(12.5))
        expect(en('12,50')).toEqual(ok(12.5))
        expect(de('1.234')).toEqual(ok(1234))
        expect(de('1.234.567')).toEqual(ok(1234567))
    })

    it('reads signs', () => {
        expect(de('-12,50')).toEqual(ok(-12.5))
        expect(de('−12,50')).toEqual(ok(-12.5))
        expect(de('12,50-')).toEqual(ok(-12.5))
        expect(de('-0')).toEqual(ok(0))
    })

    it('reads empty as no amount', () => {
        expect(de('')).toEqual(ok(null))
        expect(de('   ')).toEqual(ok(null))
        expect(de('€')).toEqual(ok(null))
    })

    it('rejects ambiguous input', () => {
        for (const input of ['1,234.56', '1.2345', '12.345.67', '1,2,3', '12abc34', '--12', '1-2']) {
            expect(de(input)).toEqual(rejected)
        }
    })

    it('passes numbers through', () => {
        expect(parseCurrency(12.345, ',')).toEqual(ok(12.345))
        expect(parseCurrency(Number.NaN, ',')).toEqual(rejected)
    })
})

describe('formatting', () => {
    it('formats for display', () => {
        expect(formatCurrency(1234.5, ',', '.')).toBe('1.234,50')
        expect(formatCurrency(-1234.5, ',', '.')).toBe('-1.234,50')
        expect(formatCurrency(-0.001, ',', '.')).toBe('0,00')
        expect(formatCurrency(null, ',', '.')).toBe('')
        expect(formatCurrency(1234567.891, '.', ',')).toBe('1,234,567.89')
    })

    it('never rounds while editing', () => {
        expect(editableCurrency(12.345, ',')).toBe('12,345')
        expect(editableCurrency(12.5, ',')).toBe('12,50')
        expect(editableCurrency(1234.5, '.')).toBe('1234.50')
        expect(editableCurrency(null, ',')).toBe('')
    })

    it('keeps the value over a focus and blur round trip', () => {
        for (const value of [12.345, 0.1, 1234567.891, -3.14159]) {
            expect(de(editableCurrency(value, ','))).toEqual(ok(value))
        }
    })

    it('normalizes bound values', () => {
        expect(normalizeCurrencyValue('')).toBeNull()
        expect(normalizeCurrencyValue(null)).toBeNull()
        expect(normalizeCurrencyValue('12.5')).toBe(12.5)
        expect(normalizeCurrencyValue(3)).toBe(3)
        expect(normalizeCurrencyValue('abc')).toBeNull()
    })
})
