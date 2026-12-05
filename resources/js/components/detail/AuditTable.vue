<script setup lang="ts">
import { __ } from '../../runtime/i18n'

/**
 * The change history of a record (owen-it audits as
 * arrays). Date and time are formatted in the page language.
 */
const props = withDefaults(
    defineProps<{
        audits: Record<string, any>[]
        /** user id => sign-in name; without it the column shows the audit's own `user_name`. */
        userEmails?: Record<string | number, string> | null
    }>(),
    { userEmails: null },
)

const locale = (): string | undefined => document.documentElement.lang || undefined

function formatDate(value: string | null | undefined): string {
    if (!value) return ''
    const date = new Date(value)
    return Number.isNaN(date.getTime()) ? '' : date.toLocaleDateString(locale(), { day: '2-digit', month: '2-digit', year: 'numeric' })
}

function formatTime(value: string | null | undefined): string {
    if (!value) return ''
    const date = new Date(value)
    return Number.isNaN(date.getTime()) ? '' : date.toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' })
}

function userName(audit: Record<string, any>): string {
    return props.userEmails?.[audit.user_id] ?? audit.user_name ?? ''
}

function display(value: unknown): string {
    if (value === null || value === undefined) return ''
    return typeof value === 'object' ? JSON.stringify(value) : String(value)
}
</script>

<template>
    <table class="min-w-full divide-y divide-gray-100" style="table-layout: fixed">
        <thead class="sticky top-0 border-b border-gray-300 bg-gray-50">
            <tr>
                <th scope="col" class="py-3 pl-2 text-left text-xs font-medium tracking-wide text-gray-500 uppercase">{{ __('Date') }}</th>
                <th scope="col" class="py-3 pr-2 text-left text-xs font-medium tracking-wide text-gray-500 uppercase">{{ __('Time') }}</th>
                <th scope="col" class="py-3 pr-2 text-left text-xs font-medium tracking-wide text-gray-500 uppercase">{{ __('User') }}</th>
                <th scope="col" class="py-3 pr-2 text-left text-xs font-medium tracking-wide text-gray-500 uppercase">{{ __('Change') }}</th>
            </tr>
        </thead>

        <tbody class="divide-y divide-gray-200 bg-white">
            <tr v-for="(audit, index) in audits" :key="`audit-${audit.id ?? index}`">
                <td class="px-3 py-2 text-sm whitespace-nowrap text-gray-900">{{ formatDate(audit.created_at) }}</td>
                <td class="px-3 py-2 text-sm whitespace-nowrap text-gray-900">{{ formatTime(audit.created_at) }}</td>
                <td class="px-3 py-2 text-sm whitespace-nowrap text-gray-900">{{ userName(audit) }}</td>
                <td class="px-3 py-2 text-sm whitespace-nowrap text-gray-900">
                    <div v-for="(value, key) in audit.new_values ?? {}" :key="key">
                        <code class="mr-1 rounded-sm p-0.5 text-xs font-bold">{{ key }}</code>
                        <code class="mx-1 rounded-sm bg-red-100 p-0.5 px-1 text-xs">{{ display(audit.old_values?.[key]) }}</code>
                        {{ __('to') }} <code class="mx-1 rounded-sm bg-green-100 p-0.5 px-1 text-xs"> {{ display(value) }}</code>
                    </div>
                </td>
            </tr>
        </tbody>
    </table>
</template>
